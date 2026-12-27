import { requireIdentity, type VerifiedIdentity } from "../cursor/identity";

export type Actor = {
  handle: string;
  displayName: string;
  steward: boolean;
};

export function actorFromIdentity(identity: VerifiedIdentity): Actor {
  const displayName =
    identity.kind === "person" && identity.name.trim() !== "" ? identity.name.trim() : "Member";
  const steward =
    identity.kind === "person" &&
    (identity.appVisibility === "private" ||
      (identity.appVisibility === "team" && identity.teamRole === "admin"));
  return {
    handle: `member:${identity.sub}`,
    displayName,
    steward,
  };
}

export async function requireActor(request: Request): Promise<Actor | Response> {
  const identity = await requireIdentity(request);
  if (identity instanceof Response) return identity;
  return actorFromIdentity(identity);
}

export function isSteward(actor: Actor): boolean {
  return actor.steward;
}
