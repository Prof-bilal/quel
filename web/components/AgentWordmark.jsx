"use client";

import { useState } from "react";
import { GhostAvatar, GhostStage } from "./GhostAvatars";

export default function AgentWordmark({ agents }) {
  const [selected, setSelected] = useState(0);
  const current = agents[selected];

  return (
    <div className="hero__intro">
      <p className="platform">Local AI runtime for Linux</p>
      <div className="wordmark">
        <h1 id="hero-title">Quel</h1>
        <div className="hero__mascots" role="group" aria-label="Select a teammate">
          {agents.map(({ avatar, name, role }, index) => (
            <button
              key={avatar}
              className={`perch perch--${avatar}`}
              aria-pressed={selected === index}
              aria-label={`${name}, ${role}`}
              onClick={() => setSelected(index)}
            >
              <GhostAvatar name={avatar} size={96} />
            </button>
          ))}
        </div>
      </div>
      <p className="lede">
        AI teammates that float on your desktop. Pick a mascot, give it skills,
        and run your team locally on 8 GB of RAM.
      </p>
      <div className="actions">
        <a className="btn btn--primary" href="#demo">
          Try the desktop <span aria-hidden="true">↓</span>
        </a>
        <a className="btn btn--ghost" href="/avatars">Meet the team</a>
      </div>
      <div className="team-preview">
        <div className="team-preview__caption" aria-live="polite" aria-atomic="true">
          <strong>{current.name}</strong> · {current.role}
          <p>{current.description}</p>
        </div>
        <div className="team-preview__window" aria-hidden="true">
          {agents.map(({ avatar }, index) => (
            <div key={avatar} className="team-preview__character" data-active={selected === index}>
              <GhostAvatar name={avatar} size={236} />
            </div>
          ))}
        </div>
        <GhostStage showcase compact />
      </div>
    </div>
  );
}
