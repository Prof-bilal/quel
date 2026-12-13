import { Inter, JetBrains_Mono } from "next/font/google";
import "./globals.css";

const inter = Inter({
  subsets: ["latin"],
  variable: "--font-inter",
  display: "swap",
});

const mono = JetBrains_Mono({
  subsets: ["latin"],
  variable: "--font-mono",
  display: "swap",
});

export const metadata = {
  title: "Quel — the zero-idle hypervisor for local AI agents",
  description:
    "Quel sandboxes, budgets and supervises any local AI agent on an 8 GB laptop. 0.00 MB idle, ~10 ms cold wake, kernel-enforced isolation.",
  openGraph: {
    title: "Quel — local AI agents, zero idle",
    description:
      "One ultra-light runtime that sandboxes, budgets and supervises your local agents.",
    type: "website",
  },
};

export default function RootLayout({ children }) {
  return (
    <html lang="en" className={`${inter.variable} ${mono.variable}`}>
      <body>
        <svg className="avatar-filter-definitions" aria-hidden="true" width="0" height="0">
          <defs>
            <filter id="quel-felt-edge" x="-16%" y="-16%" width="132%" height="132%">
              <feTurbulence type="fractalNoise" baseFrequency=".30 .42" numOctaves="3" result="fibers" />
              <feDisplacementMap in="SourceGraphic" in2="fibers" scale="7" xChannelSelector="R" yChannelSelector="G" />
            </filter>
          </defs>
        </svg>
        {children}
      </body>
    </html>
  );
}
