import AgentWordmark from "./AgentWordmark";
import DesktopDemo from "./DesktopDemo";

const AGENTS = [
  { name: "Core", role: "Coordinator", avatar: "core", description: "Keeps agents within their resource budgets." },
  { name: "Scout", role: "Researcher", avatar: "scout", description: "Finds sources and compares the evidence." },
  { name: "Builder", role: "Coder", avatar: "builder", description: "Edits code and runs checks on your machine." },
  { name: "Studio", role: "Publisher", avatar: "studio", description: "Turns your team’s findings into a draft." },
];

const STATS = [
  { label: "Idle footprint", value: "0.00", unit: "MB" },
  { label: "Cold wake", value: "10", unit: "ms" },
  { label: "10 agents live", value: "<60", unit: "MB" },
  { label: "Network exposed", value: "0", unit: "ports" },
];

export default function Hero() {
  return (
    <section className="hero" id="overview" aria-labelledby="hero-title">
      <div className="hero__inner">
        <AgentWordmark agents={AGENTS} />
        <DesktopDemo cast={AGENTS} />
        <dl className="stats">
          {STATS.map(({ label, value, unit }) => (
            <div className="stat" key={label}>
              <dt className="stat__label">{label}</dt>
              <dd className="stat__value">{value} <span>{unit}</span></dd>
            </div>
          ))}
        </dl>
      </div>
    </section>
  );
}
