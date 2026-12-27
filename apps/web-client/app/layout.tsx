import type { Metadata } from "next";
import Link from "next/link";
import { demoBrand, localizedDisplayName } from "../lib/brand";
import "./globals.css";

const title = localizedDisplayName(demoBrand, "en-AU");

export const metadata: Metadata = {
  title,
  description: "Zero-surveillance federated social and encrypted messaging on the FairSocial protocol",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en-AU">
      <body>
        <header>
          <div>
            <strong>{title}</strong>
            <div className="muted">
              Protocol {demoBrand.protocolId} · {demoBrand.primaryDomain}
            </div>
          </div>
          <nav>
            <Link href="/">Feed</Link>
            <Link href="/groups">Groups</Link>
            <Link href="/marketplace">Marketplace</Link>
            <Link href="/messages">Messages</Link>
            <Link href="/moderation">Moderation</Link>
            <Link href="/cloak">Cloak</Link>
            <Link href="/migrate">Migrate</Link>
          </nav>
        </header>
        <main>
          <p className="muted" style={{ marginTop: 0 }}>
            Live preview talks to the same-origin FairSocial API. Local runs can proxy to fairsocial-node.
          </p>
          {children}
        </main>
      </body>
    </html>
  );
}
