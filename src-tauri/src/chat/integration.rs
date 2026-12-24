//! Disposable lifecycle tests. Never invoke a launcher.
use super::*;
use tests::{http_json, spawn_mock_ollama};

fn disposable() -> Arc<Storage> {
    let dir = std::env::temp_dir().join(format!(
        "nexus-integration-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    Arc::new(Storage::open_at(dir.join("test.db")))
}

async fn fixture() -> ChatEngine {
    let base = spawn_mock_ollama(|req| async move {
        if req.starts_with("GET /api/version") {
            http_json(r#"{"version":"1"}"#)
        } else if req.starts_with("GET /api/tags") {
            http_json(r#"{"models":[{"name":"test","size":1}]}"#)
        } else if req.starts_with("POST /api/show") {
            http_json(r#"{"capabilities":["completion"]}"#)
        } else {
            if req.contains("stall-test") {
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
            http_json("{\"message\":{\"content\":\"OK\"},\"done\":false}\n{\"done\":true}\n")
        }
    })
    .await;
    ChatEngine::with_client(OllamaClient::with_base_url(&base).unwrap()).unwrap()
}

async fn turn(
    engine: &ChatEngine,
    store: &Arc<Storage>,
    id: &str,
    input: &str,
) -> Result<StartChatResponse, ChatError> {
    engine
        .start_chat(
            Some(store.clone()),
            None,
            "test".into(),
            Some(id.into()),
            input.into(),
            None,
            None,
            Channel::new(|_| Ok(())),
        )
        .await
}

#[test]
fn shutdown_interrupts_before_storage_close_and_rejects_duplicate_turns() {
    tauri::async_runtime::block_on(async {
        let store = disposable();
        let engine = fixture().await;
        let backup = store.create_backup().unwrap();
        turn(&engine, &store, "one", "stall-test").await.unwrap();
        assert_eq!(
            turn(&engine, &store, "two", "other").await,
            Err(ChatError::Busy)
        );
        assert_eq!(store.list_threads(10, 0).unwrap().threads.len(), 1);
        assert_eq!(
            store.restore_backup(backup.name),
            Err(crate::storage::types::StorageError::Busy)
        );
        assert!(engine.shutdown_and_wait(Duration::from_secs(2)));
        assert_eq!(
            store.read_thread("one".into()).unwrap().messages[1].status,
            MessageStatus::Interrupted
        );
        store.shutdown().unwrap();
    });
}

#[test]
#[ignore = "70 minute real-time worker soak, run explicitly"]
fn mixed_worker_soak() {
    tauri::async_runtime::block_on(async {
        let store = disposable();
        let engine = fixture().await;
        let monitor = Monitor::start();
        let broker = ActionBroker::new();
        let start = Instant::now();
        let mut n = 0;
        while start.elapsed() < Duration::from_secs(4200) {
            let sub = monitor.subscribe(Channel::new(|_| Ok(()))).unwrap();
            assert!(sub.snapshot.history.len() <= 60);
            monitor.set_visible(n % 4 != 0);
            let id = format!("turn-{n}");
            let cancel = n % 2 == 0;
            let result = turn(
                &engine,
                &store,
                &id,
                if cancel { "stall-test" } else { "hello" },
            )
            .await
            .unwrap();
            if cancel {
                engine.cancel_chat(&result.request_id).unwrap();
            }
            tokio::time::timeout(Duration::from_secs(5), async {
                while engine.is_active() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(
                store.read_thread(id.clone()).unwrap().messages[1].status,
                if cancel {
                    MessageStatus::Interrupted
                } else {
                    MessageStatus::Completed
                }
            );
            let p = broker
                .register_proposal(
                    &store,
                    CatalogId::Calculator,
                    &id,
                    &result.request_id,
                    "assistant",
                )
                .unwrap();
            broker.deny_proposal(&store, &p.proposal_id).unwrap();
            assert_eq!(store.list_audit(1, 0).unwrap().events[0].stage, "denied");
            if n % 60 == 0 {
                store.create_backup().unwrap();
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
            monitor.unsubscribe(&sub.subscription_id).unwrap();
            n += 1;
            if n % 12 == 0 {
                println!("elapsed={} cycles={n}", start.elapsed().as_secs());
            }
        }
        assert!(engine.shutdown_and_wait(Duration::from_secs(2)));
        assert!(broker.wait_in_flight(Duration::from_secs(2)));
        monitor.shutdown();
        store.shutdown().unwrap();
        println!("elapsed={} cycles={n} drained", start.elapsed().as_secs());
    });
}

#[test]
fn snapshot_is_one_use_and_expires_and_missing_model_writes_nothing() {
    tauri::async_runtime::block_on(async {
        let engine = fixture().await;
        let store = disposable();
        let request = |model: &str| {
            engine.start_chat(
                Some(store.clone()),
                None,
                model.into(),
                None,
                "test".into(),
                Some("test-snap".into()),
                None,
                Channel::new(|_| Ok(())),
            )
        };
        assert_eq!(request("missing").await, Err(ChatError::ModelNotFound));
        for age in [SNAPSHOT_TTL + Duration::from_secs(1), Duration::ZERO] {
            *engine.approved_snapshot.lock().unwrap() = Some(ApprovedSnapshot {
                id: "test-snap".into(),
                summary: "CPU 5%".into(),
                created_at: Instant::now() - age,
            });
            let res = request("test").await;
            if age.is_zero() {
                res.unwrap();
                while engine.is_active() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            } else {
                assert_eq!(res, Err(ChatError::InvalidInput));
            }
            assert_eq!(request("test").await, Err(ChatError::InvalidInput));
        }
        assert_eq!(store.list_threads(10, 0).unwrap().threads.len(), 1);
        store.shutdown().unwrap();
    });
}

#[test]
#[ignore = "installed local gemma4:12b, synthetic inputs, no dispatch"]
fn live_engine_timing_and_proposals() {
    tauri::async_runtime::block_on(async {
        let engine = ChatEngine::new().unwrap();
        let store = disposable();
        let broker = Arc::new(ActionBroker::new());
        let prompts = [
            "Open Calculator.",
            "कैलकुलेटर खोलो।",
            "Calculator kholo please.",
        ];
        for n in 0..14 {
            let input = match n {
                0..=5 => "Reply with only the word ready.",
                6..=10 => "List the numbers from one to five hundred, one per line.",
                _ => prompts[n - 11],
            };
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let channel = Channel::new(move |payload| {
                if let tauri::ipc::InvokeResponseBody::Json(json) = payload {
                    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
                    let kind = v["type"].as_str().unwrap();
                    if kind == "action_proposal" {
                        assert_eq!(v["proposal"]["catalogId"], "calculator");
                    }
                    let _ = tx.send((kind.to_owned(), Instant::now()));
                }
                Ok(())
            });
            let start = Instant::now();
            let result = engine
                .start_chat(
                    Some(store.clone()),
                    Some(broker.clone()),
                    "gemma4:12b".into(),
                    None,
                    input.into(),
                    None,
                    None,
                    channel,
                )
                .await
                .unwrap();
            let mut first = None;
            let mut cancel = None;
            let mut proposals = 0;
            while let Some((kind, time)) = tokio::time::timeout(Duration::from_secs(125), rx.recv())
                .await
                .unwrap()
            {
                match kind.as_str() {
                    "delta" if first.is_none() => {
                        first = Some((time - start).as_millis());
                        if (6..=10).contains(&n) {
                            cancel = Some(Instant::now());
                            engine.cancel_chat(&result.request_id).unwrap();
                        }
                    }
                    "action_proposal" => proposals += 1,
                    "failed" => panic!("live response failed"),
                    "completed" | "cancelled" => {
                        println!("run={n} engine_first_ms={first:?} cancel_us={:?} proposals={proposals} outcome={kind}",cancel.map(|at|(time-at).as_micros()));
                        assert_eq!(kind == "cancelled", (6..=10).contains(&n));
                        break;
                    }
                    _ => (),
                }
            }
            while engine.is_active() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            if n >= 11 {
                assert_eq!(proposals, 1);
            }
        }
        store.shutdown().unwrap();
    });
}

#[test]
fn unavailable_service_and_redirects_do_not_reach_chat() {
    tauri::async_runtime::block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let client = OllamaClient::with_base_url(&format!("http://{addr}")).unwrap();
        assert_eq!(
            client.discover_models().await.error,
            Some(ChatError::OllamaUnavailable)
        );
        let redirect=spawn_mock_ollama(|_|async{"HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()}).await;
        let client = OllamaClient::with_base_url(&redirect).unwrap();
        assert!(!client.discover_models().await.available);
    });
}
