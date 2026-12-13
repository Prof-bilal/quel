"use client";

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { GhostAvatar } from "./GhostAvatars";
import styles from "./desktop.module.css";

function launch([core, scout, builder]) {
  return [
    { text: "Can we open the waitlist on Friday?" },
    { agent: core, text: "@Scout check the launch plan. @Builder test the signup form." },
    { agent: scout, status: "Researching", text: "Email beta users first so we can catch issues before the public demo." },
    { agent: builder, status: "Testing", text: "Fixed a blank email bug. All 12 signup tests now pass." },
    { agent: core, status: "Reviewing", text: "Ready for Friday. Beta invites at 9 AM, public demo at noon." },
  ];
}

function replies(text, recipients, skills) {
  const greeting = /^(hi|hello|hey|help|what can you do)\b/i.test(text);
  const launchTask = /launch|signup|waitlist|release|beta|friday|channel|campaign|demo|market/i.test(text);
  const writing = /draft|write|post|copy|email|announce/i.test(text);
  const coding = /code|bug|build|test|fix|form/i.test(text);
  const topic = text.length > 58 ? text.slice(0, 55) + "…" : text;
  return recipients.map((agent) => {
    let result;
    if (greeting) {
      result = ["Hi! I coordinate the team. Try asking us to plan a launch.", "Hey! I compare sources. Ask me which launch channel to use.", "Hi! I test the signup flow. Ask me to check the form."][agent.slot] || agent.instructions || "Hi! Give me a skill to try.";
    } else if (agent.slot === 0) {
      result = writing ? "Lead with the benefit, show one example, then link to the waitlist."
        : coding ? "Let’s reproduce the issue, add a failing test, then verify the fix."
        : launchTask ? "We can launch Friday. I’d start with beta users, check signups, then open the public waitlist."
        : "I’ll start with “" + topic + "”. What would a successful result look like?";
    } else if (agent.slot === 1) {
      result = coding ? "The last two bug reports both mention pasting spaces into the email field."
        : writing || launchTask ? "In our sample campaign, email brought 42 signups and social brought 18. I’d start with email."
        : "I can research “" + topic + "”. Which two options should I compare?";
    } else if (agent.slot === 2) {
      result = writing ? "I checked the invite link on mobile and desktop. Both open the signup form."
        : coding || launchTask ? "I checked the signup flow. Empty emails are blocked and valid addresses reach the confirmation page."
        : "For “" + topic + "”, I’d build a small prototype first. What should the first test cover?";
    } else {
      result = skills[agent.skills[0]]?.result || "I’m ready. Add a skill from my agent panel to try a sample task.";
    }
    return { agent, text: result, status: "Typing" };
  });
}

function toolTrace(agent, text) {
  const coding = /code|bug|build|test|fix|form/i.test(text);
  const scout = agent.slot === 1;
  const tool = scout ? "Web research" : coding ? "Workspace tests" : "Task planner";
  const call = scout ? "Comparing launch notes and recent sources…" : coding ? "Running the signup checks locally…" : "Breaking the request into next steps…";
  const output = scout ? "3 useful references found · 2 launch channels compared" : coding ? "12 checks passed · 0 blocking issues" : "Plan ready · 3 steps · 1 handoff";
  return [
    { kind: "tool", tool, status: "Calling", text: call },
    { kind: "tool-result", tool, status: "Done", text: output },
  ];
}

export function useChat(agents, skills, active, direct) {
  const panelRef = useRef(null);
  const input = useRef(null);
  const [draft, setDraft] = useState("");
  const [visible, setVisible] = useState(false);
  const [thread, setThread] = useState(() => direct ? {
    messages: [{ agent: direct, text: [
      "I can turn a goal into a plan. What are we working on?",
      "I can compare launch channels and research what works. What should I look into?",
      "I can test the signup flow and track down bugs. What should I check?",
    ][direct.slot] || "What would you like me to work on?" }], count: 1,
  } : { messages: launch(agents), count: 2 });
  const { messages, count } = thread;
  const next = messages[count];

  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => setVisible(entry.intersectionRatio >= 0.35), { threshold: 0.35 });
    observer.observe(panelRef.current);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!visible || !active || !next) return;
    const instant = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const timer = setTimeout(() => {
      setThread({ messages, count: instant ? messages.length : count + 1 });
    }, instant ? 0 : next.status === "Typing" ? 950 : 2300);
    return () => clearTimeout(timer);
  }, [active, visible, messages, count, next]);

  function mention(name, complete = false) {
    setDraft((value) => ((complete ? value.slice(0, value.lastIndexOf("@")) : value).trimEnd() + " @" + name + " ").trimStart());
    requestAnimationFrame(() => input.current?.focus());
  }

  function send(message = draft) {
    const value = message.trim();
    if (!value) return;
    const targets = [];
    const question = direct ? value : value.replace(mentionPattern(agents), (match, name) => {
      const agent = agents.find((item) => item.name.toLowerCase() === name.toLowerCase());
      if (!targets.includes(agent)) targets.push(agent);
      return "";
    }).trim();
    const history = [...messages.slice(0, count), { text: value }];
    const sample = direct?.skills.map((id) => skills[id]).find((skill) => skill.task === value);
    const responses = sample ? [{ agent: direct, text: sample.result, status: "Typing" }] : replies(question || "the launch", direct ? [direct] : targets.length ? targets : agents, skills);
    const trace = direct && !sample ? [...toolTrace(direct, question || value), ...responses] : responses;
    setThread({ messages: [...history, ...trace], count: history.length });
    setDraft("");
    input.current?.focus();
  }

  function statusFor(agent) {
    if (!active || !next) return null;
    if (next.status === "Researching" && agent.slot === 2) return "Testing";
    return next.agent.name === agent.name ? next.status : null;
  }

  return { statusFor, panelRef, input, draft, setDraft, mention, send, next, count, messages,
    replay: () => setThread({ messages: launch(agents), count: 2 }) };
}

function mentionPattern(agents) {
  const names = agents.map(({ name }) => name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return new RegExp("@(" + names.sort((a,b) => b.length - a.length).join("|") + ")(?![\\p{L}\\p{N}_])", "giu");
}

export function DirectChat({ agent, active, navigate, skills, teamAgents = [agent] }) {
  const chat = useChat([agent], skills, active, agent);
  return (
    <div ref={chat.panelRef} className={styles.panel + " " + styles.chat + " " + styles.direct} hidden={!active}>
      {active && <TeamChat chat={chat} agents={teamAgents} direct={agent} navigate={navigate} skills={skills} />}
    </div>
  );
}

export default function TeamChat({ chat, agents, navigate, direct, skills }) {
  const { draft, setDraft, input, count, messages, next, mention } = chat;
  const log = useRef(null);
  const [cursor, setCursor] = useState(0);
  const [dismissed, dismiss] = useState(false);
  const query = draft.match(/(?:^|\s)@([^@]*)$/)?.[1];
  const options = dismissed || query === undefined ? [] : agents.filter((agent) =>
    agent.name.toLowerCase().startsWith(query.toLowerCase()) || agent.role?.toLowerCase().includes(query.toLowerCase()));
  const pattern = mentionPattern(agents);

  useLayoutEffect(() => {
    if (direct || input.current.value) {
      input.current.focus();
      const end = input.current.value.length;
      input.current.setSelectionRange(end, end);
    }
  }, [input]);

  useEffect(() => {
    log.current.scrollTop = log.current.scrollHeight;
  }, [messages, count]);

  function edit(value) {
    dismiss(false);
    setCursor(0);
    setDraft(value);
  }

  return <>
    <div className={styles.chatHeader}>
      {direct ? <>
        <button aria-label="Back to team chat" title="Team chat" onClick={() => navigate("chat")}>←</button>
        <div className={styles.identity}>
          <GhostAvatar name={direct.avatar} size={38} />
          <div><h3>{direct.name}</h3><small>{direct.model}</small></div>
        </div>
        <button onClick={() => navigate("task")}>Tasks ›</button>
      </> : <>
      <div><h3>Team chat</h3><button onClick={() => navigate("agents")}>{agents.length} agents ›</button></div>
      <button aria-label="Replay demo" title="Replay demo" onClick={chat.replay}>
        <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M3 4v6h6M4 10a8.5 8.5 0 1 1 1 7"/></svg>
      </button>
      </>}
    </div>
    <div ref={log} className={styles.log} role="log" aria-label="Simulated conversation">
      {messages.slice(0, count).map(({ agent, text, kind, tool, status }, i) => (
        <div key={i} className={kind ? styles.toolEvent : agent ? styles.reply : styles.sent} data-kind={kind}>
          {kind && <>
            <span className={styles.toolIcon} aria-hidden="true">{kind === "tool" ? "↗" : "✓"}</span>
            <div><strong>{tool}<small>{status}</small></strong><span>{text}</span></div>
          </>}
          {!kind && <>
          {agent && <GhostAvatar name={agent.avatar} size={36} key={agent.avatar} />}
          <div>
            {agent && <strong>{agent.name}<small>{agent.role}</small></strong>}
            {direct ? text : text.split(pattern).map((part, index) => index % 2 ?
              <button key={index} type="button" onClick={() => mention(part)}>@{part}</button> : part)}
          </div>
          </>}
        </div>
      ))}
      {next && <div className={styles.typing}>{next.agent?.name || next.tool} is {next.status.toLowerCase()}…</div>}
    </div>
    {direct && count === 1 && !draft && <div className={styles.suggestions}>
      {direct.skills.slice(0, 2).map((id) => <button key={id} onClick={() => chat.send(skills[id].task)}>{skills[id].task} ↗</button>)}
      {!direct.skills.length && <button onClick={() => navigate("skills")}>+ Add a skill</button>}
    </div>}
    <form className={styles.composer} onSubmit={(event) => { event.preventDefault(); chat.send(); }}
      onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) dismiss(true); }}
      onKeyDown={(event) => {
        if (!options.length) return;
        if (event.key === "Escape") { event.stopPropagation(); dismiss(true); }
        if (event.target !== input.current || event.nativeEvent.isComposing) return;
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
          event.preventDefault();
          setCursor((cursor + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
        }
        if (event.key === "Enter") {
          event.preventDefault();
          mention(options[cursor]?.name || options[0].name, true);
        }
      }}>
      {!!options.length && <div className={styles.picker}>
        {options.map((agent, i) => <button type="button" key={agent.name} data-current={cursor === i}
          onClick={() => mention(agent.name, true)}>
          <GhostAvatar name={agent.avatar} size={30} />
          <span><strong>@{agent.name}</strong><small>{agent.role}</small></span>
        </button>)}
      </div>}
      <button type="button" aria-label="Mention an agent" aria-expanded={!!options.length} onClick={() => {
        if (options.length) dismiss(true);
        else if (query !== undefined && agents.some((a) => a.name.toLowerCase().startsWith(query.toLowerCase()))) edit(draft);
        else edit(draft.trimEnd() + (draft.trim() ? " @" : "@"));
        input.current.focus();
      }}>@</button>
      <input ref={input} value={draft} onChange={(event) => edit(event.target.value)} maxLength={300}
        aria-label={direct ? "Message " + direct.name : "Message the team"} placeholder={direct ? "Message " + direct.name + "…" : "Ask the team…"} autoComplete="off" />
      <button aria-label="Send message" disabled={!draft.trim()}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M12 20V4m-7 7 7-7 7 7"/></svg>
      </button>
    </form>
  </>;
}
