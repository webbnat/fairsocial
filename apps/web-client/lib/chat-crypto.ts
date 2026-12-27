const encoder = new TextEncoder();
const decoder = new TextDecoder();

function b64(bytes: ArrayBuffer | Uint8Array): string {
  const arr = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  let out = "";
  arr.forEach((b) => {
    out += String.fromCharCode(b);
  });
  return btoa(out);
}

function fromB64(value: string): Uint8Array<ArrayBuffer> {
  const bin = atob(value);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) out[i] = bin.charCodeAt(i);
  return out;
}

function hex(bytes: ArrayBuffer | Uint8Array): string {
  const arr = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  return Array.from(arr)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

function fromHex(value: string): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(value.length / 2);
  for (let i = 0; i < out.length; i += 1) out[i] = parseInt(value.slice(i * 2, i * 2 + 2), 16);
  return out;
}

function asBufferSource(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy;
}

export type RoomKeyState = {
  epoch: number;
  rawKeyB64: string;
};

function epochKey(roomId: string, epoch: number) {
  return `fairsocial.room.${roomId}.epoch.${epoch}`;
}

export function loadRoomKey(roomId: string, epoch?: number): RoomKeyState | null {
  if (typeof epoch === "number") {
    const raw = localStorage.getItem(epochKey(roomId, epoch));
    if (raw) return JSON.parse(raw) as RoomKeyState;
  }
  const raw = localStorage.getItem(`fairsocial.room.${roomId}`);
  return raw ? (JSON.parse(raw) as RoomKeyState) : null;
}

export function saveRoomKey(roomId: string, state: RoomKeyState) {
  localStorage.setItem(`fairsocial.room.${roomId}`, JSON.stringify(state));
  localStorage.setItem(epochKey(roomId, state.epoch), JSON.stringify(state));
}

export async function createRoomKey(roomId: string, epoch: number): Promise<RoomKeyState> {
  const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, true, [
    "encrypt",
    "decrypt",
  ]);
  const raw = await crypto.subtle.exportKey("raw", key);
  const state = { epoch, rawKeyB64: b64(raw) };
  saveRoomKey(roomId, state);
  return state;
}

async function importAes(rawKeyB64: string) {
  return crypto.subtle.importKey("raw", fromB64(rawKeyB64), "AES-GCM", false, [
    "encrypt",
    "decrypt",
  ]);
}

async function hmacTag(frankingKey: Uint8Array, plaintext: string, metadata: string) {
  const key = await crypto.subtle.importKey(
    "raw",
    asBufferSource(frankingKey),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const data = encoder.encode(`${plaintext}|${metadata}`);
  return hex(await crypto.subtle.sign("HMAC", key, data));
}

export async function encryptChatMessage(roomId: string, epoch: number, plaintext: string) {
  let state = loadRoomKey(roomId, epoch);
  if (!state || state.epoch !== epoch) {
    state = await createRoomKey(roomId, epoch);
  }
  const aes = await importAes(state.rawKeyB64);
  const frankingKey = crypto.getRandomValues(new Uint8Array(32));
  const payload = JSON.stringify({ body: plaintext, franking_key_hex: hex(frankingKey) });
  const nonce = crypto.getRandomValues(new Uint8Array(12));
  const ciphertext = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv: asBufferSource(nonce) },
    aes,
    encoder.encode(payload),
  );
  const nonceHex = hex(nonce);
  const ciphertextHex = hex(ciphertext);
  const metadata = `${roomId}|${epoch}|${nonceHex}|${ciphertextHex}`;
  const frankingTag = await hmacTag(frankingKey, plaintext, metadata);
  return {
    nonce_hex: nonceHex,
    ciphertext_hex: ciphertextHex,
    franking_tag_hex: frankingTag,
    sender_verifying_key_hex: "web-demo",
    sender_signature_hex: "web-demo",
  };
}

export async function decryptChatMessage(
  roomId: string,
  epoch: number,
  nonceHex: string,
  ciphertextHex: string,
): Promise<{ body: string; frankingKeyHex: string } | null> {
  const state = loadRoomKey(roomId, epoch);
  if (!state || state.epoch !== epoch) return null;
  try {
    const aes = await importAes(state.rawKeyB64);
    const opened = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: fromHex(nonceHex) },
      aes,
      fromHex(ciphertextHex),
    );
    const payload = JSON.parse(decoder.decode(opened)) as {
      body: string;
      franking_key_hex: string;
    };
    return { body: payload.body, frankingKeyHex: payload.franking_key_hex };
  } catch {
    return null;
  }
}
