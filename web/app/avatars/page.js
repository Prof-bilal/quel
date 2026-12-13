import Image from "next/image";
import Link from "next/link";
import { GhostAvatar, GhostStage } from "@/components/GhostAvatars";
import styles from "./preview.module.css";

export const metadata = {
  title: "Quel avatar concepts",
  robots: { index: false, follow: false },
};

const CAST = [
  { name: "Core", role: "Coordinator", detail: "Golden felt, espresso headphones, and a boom mic." },
  { name: "Scout", role: "Researcher", detail: "Seafoam felt and oversized binoculars." },
  { name: "Builder", role: "Coder", detail: "Lilac felt, a ribbed hard hat, and a wrench." },
  { name: "Studio", role: "Publisher", detail: "Coral felt and a pocket clipboard." },
];

export default function AvatarPreview() {
  return (
    <main className={`hero ${styles.preview}`}>
      <div className={styles.inner}>
        <Link className={styles.back} href="/">← Quel home</Link>
        <a className={styles.logo} href="/quel.svg" download aria-label="Download Quel logo as SVG">
          <Image src="/quel.svg" width={84} height={84} alt="Quel" unoptimized />
        </a>
        <h1>Quel mascots</h1>
        <p className={styles.description}>
          Meet the four felt ghosts in Quel’s local agent team.
        </p>
        <ul className={`agent-roster ${styles.cast}`} aria-label="Quel avatar concepts">
          {CAST.map(({ name, role, detail }) => (
            <li className={styles.character} key={name}>
              <GhostAvatar name={name.toLowerCase()} size={176} />
              <h2>{name}</h2>
              <p className={styles.role}>{role}</p>
              <p>{detail}</p>
              <GhostAvatar className={styles.thumbnail} name={name.toLowerCase()} size={24} />
            </li>
          ))}
        </ul>
        <GhostStage showcase />
      </div>
    </main>
  );
}
