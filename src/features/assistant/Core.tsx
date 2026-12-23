// Two continuous families of projected loops form the decorative filament.
function filament(layer: number) {
  const phase = layer / 60
  const points = []
  for (let n = 0; n <= 180; n++) {
    const angle = (n * Math.PI) / 90
    const r = 69 + 13 * Math.sin(3 * angle + phase * 3.4) + 9 * Math.cos(2 * angle - phase * 5)
    const x = r * Math.cos(angle) + 18 * Math.sin(phase * 4 + angle)
    const y = r * Math.sin(angle) + 14 * Math.sin(phase * 5 + 2 * angle)
    points.push(x.toFixed(1) + ',' + y.toFixed(1))
  }
  return 'M' + points.join(' ') + 'Z'
}
const curves = Array.from({ length: 61 }, (_, i) => <path key={i} d={filament(i)} />)

export function Core() {
  return (
    <svg className="core" viewBox="-180 -120 360 240" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="ice" x1="0" x2=".9" y1=".2" y2=".85">
          <stop stopColor="#c6efff" />
          <stop offset=".35" stopColor="#70c6ff" />
          <stop offset=".62" stopColor="#528eff" />
          <stop offset="1" stopColor="#ad9fff" />
        </linearGradient>
        <radialGradient id="halo">
          <stop stopColor="#427afa" stopOpacity=".18" />
          <stop offset="1" stopColor="#427afa" stopOpacity="0" />
        </radialGradient>
        <g id="mesh" stroke="url(#ice)" strokeWidth=".68" strokeOpacity=".65">
          {curves}
        </g>
      </defs>
      <ellipse rx="165" ry="118" fill="url(#halo)" />
      <circle r="109" strokeDasharray="1 5" stroke="#729ced" strokeOpacity=".45" />
      <use href="#mesh" className="bloom" />
      <use href="#mesh" />
    </svg>
  )
}
