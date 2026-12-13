"use client";

import TeamChat, { DirectChat, useChat } from "./TeamChat";
import DesktopRail from "./DesktopRail";
import Image from "next/image";
import { useRef, useState } from "react";
import { GhostAvatar } from "./GhostAvatars";
import styles from "./desktop.module.css";

const SKILLS = [
  { name: "Web research", description: "Compare sources and summarize findings.", task: "Compare two launch channels", result: "An email reaches existing users. A public demo reaches new developers. Send the email first to catch issues before the demo." },
  { name: "Code review", description: "Check a change for common mistakes.", task: "Review the signup form", result: "The form accepts blank names. Trim whitespace before saving and add a test for an empty submission." },
  { name: "Writing", description: "Turn rough notes into a clear draft.", task: "Write a release note", result: "Meet your desktop team. Pick a mascot, connect a skill, and drag your new teammate anywhere on the desktop." },
  { name: "Planning", description: "Break a goal into the next concrete steps.", task: "Plan a product demo", result: "1. Create a research agent.\n2. Connect Web research.\n3. Run a comparison and share the summary." },
];

const PLUGINS = [
  ["GitHub", "Review issues and pull requests."],
  ["Calendar", "Read upcoming events."],
  ["Local files", "Search documents in a selected folder."],
];

const LOCATIONS = [[14, 16], [85, 22], [49, 83], [95, 81], [50, 5], [5, 77]];

function FloatingAgent({ agent, active, status, open, move }) {
  const drag = useRef(null);
  function start(event) {
    if (event.button !== 0 || !event.isPrimary) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, y: event.clientY, startX: agent.x, startY: agent.y, moved: false };
  }
  function reposition(event) {
    const origin = drag.current;
    if (!origin || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
    if (!origin.moved && Math.hypot(event.clientX - origin.x, event.clientY - origin.y) < 5) return;
    origin.moved = true;
    const area = event.currentTarget.parentElement.getBoundingClientRect();
    move([
      origin.startX + (event.clientX - origin.x) * 100 / area.width,
      origin.startY + (event.clientY - origin.y) * 100 / area.height,
    ]);
  }
  return (
    <button className={styles.float} aria-label={`Open ${agent.name}`} aria-pressed={active}
      style={{ left: agent.x + "%", top: agent.y + "%" }}
      onPointerDown={start} onPointerMove={reposition}
      onPointerCancel={() => { drag.current = null; }}
      onClick={(event) => {
        if (!event.detail || !drag.current?.moved) open();
        drag.current = null;
      }}
      onKeyDown={(event) => {
        const steps = { ArrowUp: [0, -5], ArrowDown: [0, 5], ArrowLeft: [-5, 0], ArrowRight: [5, 0] };
        const step = steps[event.key];
        if (!step) return;
        event.preventDefault();
        move([agent.x + step[0], agent.y + step[1]]);
      }}>
      <GhostAvatar name={agent.avatar} size={90} />
      <span>{agent.name}{status && <b>{status}</b>}</span>
    </button>
  );
}

function AgentForm({ cast, save, cancel, names }) {
  const [avatar, setAvatar] = useState("studio");
  const [error, setError] = useState("");
  return (
    <form className={styles.form} onSubmit={(event) => {
      event.preventDefault();
      const fields = new FormData(event.currentTarget);
      const name = fields.get("name").trim();
      if (!name) return setError("Enter an agent name.");
      if (names.some((n) => n.toLowerCase() === name.toLowerCase())) return setError("Choose a different name for this agent.");
      save({ name, avatar, model: fields.get("model"), instructions: fields.get("instructions").trim(), skills: [] });
    }}>
      <h3>New agent</h3>
      <label>Name<input name="name" placeholder="e.g. Nova" maxLength={24} required /></label>
      <fieldset><legend>Choose a mascot</legend>
        <div className={styles.choices}>
          {cast.map((item) => (
            <button type="button" key={item.avatar} aria-pressed={avatar === item.avatar}
              onClick={() => setAvatar(item.avatar)}>
              <GhostAvatar name={item.avatar} size={46} />{item.name}
            </button>
          ))}
        </div>
      </fieldset>
      <label>Instructions<textarea name="instructions" rows={2} maxLength={180} placeholder="What should your agent do?" /></label>
      <label>Model<select name="model"><option>Ollama · Local</option><option>Claude</option><option>GPT</option><option>Gemini</option></select></label>
      {error && <p role="alert">{error}</p>}
      <div className={styles.actions}><button type="button" onClick={cancel}>Cancel</button><button className={styles.primary}>Create agent</button></div>
    </form>
  );
}

export default function DesktopDemo({ cast }) {
  const [agents, setAgents] = useState(() => cast.slice(0, 3).map((item, index) => ({
    ...item, slot: index, instructions: item.description, model: "Ollama · Local", skills: [[3], [0], [1]][index],
    x: LOCATIONS[index][0], y: LOCATIONS[index][1],
  })));
  const [selected, select] = useState(0);
  const [panel, show] = useState("chat");
  const [skills, setSkills] = useState(SKILLS);
  const [detail, setDetail] = useState(null);
  const [error, setError] = useState("");
  const [plugins, setPlugins] = useState([]);
  const [labels, setLabels] = useState(true);
  const current = agents[selected];
  const chat = useChat(agents, skills, panel === "chat");

  function navigate(next) {
    setError("");
    setDetail(null);
    show(next);
  }

  function update(index, changes) {
    setAgents((team) => team.map((agent, i) => i === index ? { ...agent, ...changes } : agent));
  }

  function openAgent(index) {
    select(index);
    navigate("direct");
  }

  function saveSkill(event) {
    event.preventDefault();
    const fields = new FormData(event.currentTarget);
    const name = fields.get("name").trim();
    const description = fields.get("description").trim();
    if (!name || !description) return setError("Enter a name and description.");
    if (skills.some((item) => item.name.toLowerCase() === name.toLowerCase())) return setError("This skill already exists.");
    setSkills([...skills, { name, description, task: `Try ${name}`, result: `Sample workflow for ${name}\n1. Review the instructions.\n2. ${description}\n3. Return the result for review.` }]);
    update(selected, { skills: [...current.skills, skills.length] });
    navigate("task");
  }

  return (
    <section className={styles.desktop} id="demo" aria-label="Interactive desktop demo"
      onKeyDown={(event) => { if (event.key === "Escape") navigate(null); }}>
      <div className={styles.bar}>
        <Image src="/quel.svg" alt="" width={21} height={21} unoptimized />
        <h2>Quel desktop</h2><span>Interactive demo</span>
        <button onClick={() => navigate(panel ? null : "chat")} aria-expanded={!!panel}>
          {panel ? "Hide panel" : "Show panel"}
        </button>
      </div>
      <div className={styles.workspace} data-open={!!panel}>
        <DesktopRail panel={panel} navigate={navigate} />
        <div ref={chat.panelRef} className={styles.panel + " " + styles.chat} hidden={panel !== "chat"}>
          {panel === "chat" && <TeamChat chat={chat} agents={agents} navigate={navigate} />}
        </div>
        {agents.map((agent, index) => (
          <DirectChat key={agent.name} agent={agent} teamAgents={agents} skills={skills} navigate={navigate}
            active={panel === "direct" && selected === index} />
        ))}
        {panel && panel !== "chat" && panel !== "direct" && <div className={styles.panel}>
          <div className={styles.content} key={panel}>
            {panel === "plugins" && <>
              <h3>Plugins</h3>
              <p>Try connecting tools in this demo workspace.</p>
              {PLUGINS.map(([name, description]) => {
                const connected = plugins.includes(name);
                return (
                  <button key={name} className={styles.row} aria-pressed={connected}
                    onClick={() => setPlugins(connected ? plugins.filter((item) => item !== name) : [...plugins, name])}>
                    <span><strong>{name}</strong><small>{description}</small></span>
                    <span>{connected ? "Disconnect" : "Connect"}</span>
                  </button>
                );
              })}
            </>}
            {panel === "providers" && <>
              <h3>Providers and quota</h3>
              <p>Demo usage · choose a model for {current.name}</p>
              {["Ollama · Local", "Claude", "GPT", "Gemini"].map((model, index) => (
                <button className={styles.row} key={model} aria-pressed={current.model === model}
                  onClick={() => update(selected, { model })}>
                  <span>{model}<small>{["Local compute", "24% used", "12% used", "8% used"][index]}</small></span>
                  <span>{current.model === model ? "✓ Selected" : "Select"}</span>
                </button>
              ))}
            </>}
            {panel === "social" && <>
              <h3>Social Hub</h3>
              <p>Try a shared workflow with {current.name}.</p>
              {SKILLS.map((skill, index) => (
                <button key={skill.name} className={styles.row} onClick={() => {
                  update(selected, { skills: [...new Set([...current.skills, index])], output: skill.result });
                  navigate("task");
                }}>
                  <span>{skill.task}<small>{skill.name}</small></span><span>Try →</span>
                </button>
              ))}
            </>}
            {panel === "settings" && <>
              <h3>Settings</h3>
              <button className={styles.row} role="switch" aria-checked={labels} onClick={() => setLabels(!labels)}>
                <span>Desktop agent names</span><span>{labels ? "On" : "Off"}</span>
              </button>
              <button onClick={() => setAgents(agents.map((agent) => ({
                ...agent, x: LOCATIONS[agent.slot][0], y: LOCATIONS[agent.slot][1],
              })))}>Reset agent positions</button>
            </>}
            {panel === "about" && <>
              <h3>About Quel</h3>
              <p>Quel brings AI agents to your Linux desktop. This interactive preview simulates tasks and connections in the browser. Refresh to reset your workspace.</p>
              <a href="/avatars">Meet the mascots ↗</a>
            </>}
            {panel === "agents" && <>
              <h3>Agent bar</h3>
              {agents.map((agent, index) => (
                <button key={agent.name} className={styles.row + " " + styles.member} onClick={() => openAgent(index)}>
                  <GhostAvatar name={agent.avatar} size={43} />
                  <span><strong>{agent.name}</strong><small>{agent.role || agent.model}</small></span>
                  <span aria-hidden="true">›</span>
                </button>
              ))}
              {agents.length < LOCATIONS.length ?
                <button className={styles.primary} onClick={() => navigate("create")}>+ New agent</button> :
                <p>All six demo slots are in use. Select a custom agent to remove it.</p>}
            </>}
            {panel === "create" && <AgentForm cast={cast} names={agents.map((agent) => agent.name)}
              cancel={() => navigate("agents")} save={(agent) => {
                const slot = LOCATIONS.findIndex((_, i) => !agents.some((agent) => agent.slot === i));
                const [x, y] = LOCATIONS[slot];
                setAgents([...agents, { ...agent, slot, x, y }]);
                select(agents.length);
                navigate("skills");
              }} />}
            {(panel === "task" || panel === "skills") && <label className={styles.target}>
              Agent<select value={selected} onChange={(event) => { select(Number(event.target.value)); setDetail(null); }}>
                {agents.map((agent, index) => <option key={agent.name} value={index}>{agent.name}</option>)}
              </select>
            </label>}
            {panel === "skills" && <>
              <h3>Skills</h3>
              {skills.map((skill, index) => {
                const connected = current.skills.includes(index);
                return <div className={styles.skill} key={skill.name}>
                  <button className={styles.row} aria-expanded={detail === index}
                    onClick={() => setDetail(detail === index ? null : index)}>
                    <span><strong>{skill.name}</strong><small>{skill.description}</small></span>
                    <span>{connected ? "✓ Added" : "+"}</span>
                  </button>
                  {detail === index && <div className={styles.detail}>
                    <p>Sample task · {skill.task}</p>
                    <button onClick={() => {
                      update(selected, { skills: connected ? current.skills.filter((id) => id !== index) : [...current.skills, index], output: null });
                      setDetail(null);
                    }}>{connected ? "Disconnect" : "Connect"} {skill.name}</button>
                  </div>}
                </div>;
              })}
              <div className={styles.actions}>
                <button onClick={() => navigate("new-skill")}>+ New skill</button>
                <button className={styles.primary} onClick={() => navigate("task")}>Try a task →</button>
              </div>
            </>}
            {panel === "new-skill" && <form className={styles.form} onSubmit={saveSkill}>
              <h3>New skill for {current.name}</h3>
              <label>Name<input name="name" required maxLength={32} placeholder="e.g. Summarize notes" /></label>
              <label>Description<textarea name="description" required maxLength={160} rows={3} placeholder="What should this skill do?" /></label>
              {error && <p role="alert">{error}</p>}
              <div className={styles.actions}>
                <button type="button" onClick={() => navigate("skills")}>Cancel</button>
                <button className={styles.primary}>Create & connect</button>
              </div>
            </form>}
            {panel === "task" && <>
              <button className={styles.back} onClick={() => navigate("agents")}>← Agent bar</button>
              <small>{current.model}</small>
              <button onClick={() => navigate("direct")}>Message {current.name}</button>
              {current.instructions && <p>{current.instructions}</p>}
              <h4>Sample tasks</h4>
              {!current.skills.length && <p>Connect a skill to give {current.name} a task.</p>}
              {current.skills.map((id) => (
                <button className={styles.row} key={id} onClick={() => update(selected, { output: skills[id].result })}>
                  <span>{skills[id].task}</span> ↗
                </button>
              ))}
              {current.output && <div className={styles.output} role="status"><strong>Sample output</strong><p>{current.output}</p></div>}
              <button className={styles.primary} onClick={() => navigate("skills")}>Manage skills</button>
              {!current.role && <button onClick={() => {
                setAgents(agents.filter((_, index) => index !== selected));
                select(0);
                navigate("agents");
              }}>Remove agent</button>}
            </>}
          </div>
        </div>}
        <div className={styles.field} data-labels={labels}>
          <div className={styles.bounds}>
            {agents.map((agent, index) => (
              <FloatingAgent key={agent.name} agent={agent} active={panel === "chat" ? !!chat.statusFor(agent) : selected === index}
                status={chat.statusFor(agent)}
                open={() => openAgent(index)}
                move={([x, y]) => update(index, { x: Math.max(0, Math.min(100, x)), y: Math.max(0, Math.min(100, y)) })} />
            ))}
          </div>
          <span className={styles.hint}>{panel === "chat" ? "Use @ to bring agents into the chat" : "Drag an agent or select one to try a task"}</span>
        </div>

      </div>
    </section>
  );
}
