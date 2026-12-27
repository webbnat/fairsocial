import type { Metadata } from "next";
import Link from "next/link";
import "./globals.css";

export const metadata: Metadata = {
  title: "SovereignNet",
  description: "Zero-surveillance federated social and encrypted messaging",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body>
        <header>
          <strong>SovereignNet</strong>
          <nav>
            <Link href="/">Feed</Link>
            <Link href="/groups">Groups</Link>
            <Link href="/marketplace">Marketplace</Link>
            <Link href="/messages">Messages</Link>
            <Link href="/cloak">Cloak</Link>
            <Link href="/migrate">Migrate</Link>
          </nav>
        </header>
        <main>{children}</main>
      </body>
    </html>
  );
}
