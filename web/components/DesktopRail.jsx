import styles from "./desktop.module.css";

const destinations = [
  ["chat", "Team chat", "M6 4h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8l-6 4v-5a3 3 0 0 1-1-2V7a3 3 0 0 1 3-3ZM8 9h8m-8 4h5"],
  ["agents", "Agent bar", "M12 3v4M9 3h3M5 7h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V9q0-2 2-2ZM8 12v3m8-3v3M1 12v3m22-3v3"],
  ["plugins", "Plugins", "m14 4 6 6m-4-4 3-3m-1 5 3-3M9 9l6 6-4 4a4.24 4.24 0 0 1-6-6l4-4Zm-2 2 2-2m2 6 2-2M5 19l-3 3"],
  ["skills", "Skills", "M10 4c1 7 2 8 8 9-6 1-7 2-8 8-1-6-2-7-8-8 6-1 7-2 8-9Zm9-2v6m-3-3h6"],
  ["providers", "Providers and quota", "M3 18a10 10 0 1 1 18 0M12 15l5-6M5 13h1m6-8v1m6 7h1M10 16a2 2 0 1 0 4 0 2 2 0 1 0-4 0"],
  ["social", "Social Hub", "M3 20v-2a5 5 0 0 1 5-5h3a5 5 0 0 1 5 5v2M6 7a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0M17 4a3.5 3.5 0 0 1 0 7m1 3q4 1 4 6"],
  ["settings", "Settings", "M3 7h4m4 0h10M3 17h10m4 0h4M7 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0m6 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0"],
  ["about", "About", "M12 21a9 9 0 1 0 0-18 9 9 0 1 0 0 18Zm0-10v5m0-9v.5"],
];

export default function DesktopRail({ panel, navigate }) {
  const active = { direct: "chat", create: "agents", task: "agents", "new-skill": "skills" }[panel] ?? panel;
  return (
    <nav className={styles.rail} aria-label="Desktop panel">
      {destinations.map(([id, label, path]) => (
        <button key={id} type="button" aria-label={label} aria-pressed={active === id}
          onClick={() => navigate(id === panel ? null : id)}>
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d={path} />
          </svg>
          <span aria-hidden="true">{label}</span>
        </button>
      ))}
    </nav>
  );
}
