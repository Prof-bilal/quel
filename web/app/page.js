import Image from "next/image";
import Hero from "@/components/Hero";

const AGENTS = [
  "freebuff",
  "Claude Code",
  "Codex CLI",
  "Ollama",
  "llama.cpp",
  "DeepSeek",
  "Anthropic",
  "OpenAI",
  "Gemini",
];

function Marquee() {
  const row = [...AGENTS, ...AGENTS];
  return (
    <section className="trust" id="agents" aria-label="Works with">
      <p className="trust__label">Supervises the agents you already run</p>
      <div className="trust__viewport">
        <ul className="trust__track">
          {row.map((agent, index) => (
            <li className="trust__item" key={`${agent}-${index}`}>
              {agent}
              <span className="trust__sep" aria-hidden="true" />
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}

export default function Page() {
  return (
    <>
      <header className="nav">
        <div className="nav__inner">
          <a className="brand" href="/" aria-label="Quel home">
            <Image src="/quel.svg" width={38} height={38} alt="" unoptimized />
            Quel
          </a>

          <nav className="nav__links" aria-label="Main">
            <a href="/avatars">Mascots</a>
            <a href="#agents">Agents</a>
            <a href="#demo">Desktop demo</a>
          </nav>

          <div className="nav__actions">
            <a className="btn btn--primary btn--sm" href="#early-access">
              Early access <span aria-hidden="true">↗</span>
            </a>
          </div>
        </div>
      </header>

      <main>
        <Hero />
        <Marquee />
      </main>

      <footer className="footer" id="early-access">
        <div className="footer__inner">
          <p className="footer__brand">Quel</p>
          <p className="footer__note">
            Local agents, supervised. Built on Linux, designed for 8 GB laptops.
          </p>
          <p className="footer__copy">© 2026 Quel</p>
        </div>
      </footer>
    </>
  );
}
