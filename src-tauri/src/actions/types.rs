use crate::storage::types::AppPolicyValue;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CatalogId {
    Notepad,
    Calculator,
}

impl CatalogId {
    pub const ALL: [Self; 2] = [Self::Notepad, Self::Calculator];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Notepad => "notepad",
            Self::Calculator => "calculator",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "notepad" => Some(Self::Notepad),
            "calculator" => Some(Self::Calculator),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Notepad => "Notepad",
            Self::Calculator => "Calculator",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Notepad => "Windows Notepad text editor",
            Self::Calculator => "Windows Calculator",
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ActionError {
    UnsupportedProtocol,
    UnknownCatalogId,
    Disabled,
    TargetUnavailable,
    ProposalExpired,
    ProposalNotFound,
    Busy,
    RateLimited,
    Denied,
    ConfirmationUnavailable,
    StorageFailed,
    DispatchFailed,
    AuditUncertain,
    InvalidInput,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Denied,
    Expired,
    Executing,
    Dispatched,
    Failed,
    UnknownOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub id: CatalogId,
    pub name: String,
    pub description: String,
    pub policy: AppPolicyValue,
    pub available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ActionProposal {
    pub proposal_id: String,
    pub catalog_id: CatalogId,
    pub app_name: String,
    pub action_label: String,
    pub thread_id: String,
    pub request_id: String,
    pub created_at_utc: String,
    pub expires_at_utc: String,
    pub status: ProposalStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ActionExecutionResult {
    pub proposal_id: String,
    pub status: ProposalStatus,
    pub message: String,
}
