// The optional feature modules own separate native sessions. Keep them out of
// the core dependency graph while allowing cache operations to release them.
interface Session {
  root?: string;
  unload: () => Promise<boolean>;
}

const sessions = new Map<string, Session>();

export function trackSession(id: string, session: Session) {
  sessions.set(id, session);
}

export function hasManagedSession(root: string) {
  return Array.from(sessions.values()).some((session) => session.root === root);
}

export async function releaseSessions(filter?: { id?: string; root?: string }) {
  const results = await Promise.all(
    Array.from(sessions, async ([id, session]) => {
      if (
        filter &&
        (filter.root !== session.root || (filter.id && filter.id !== id))
      )
        return false;
      const released = await session.unload();
      if (sessions.get(id) === session) sessions.delete(id);
      return released;
    }),
  );
  return results.some(Boolean);
}
