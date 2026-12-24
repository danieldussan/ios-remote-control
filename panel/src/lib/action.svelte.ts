/** One user action at a time, whose failure is always kept to be shown. */
export class Action {
  busy = $state(false);
  error = $state<string | null>(null);
  /** The agent's error code, to choose the message. */
  code = $state<string | null>(null);

  async run<T>(fn: () => Promise<T>): Promise<T | undefined> {
    this.busy = true;
    this.error = this.code = null;
    try {
      return await fn();
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      this.code = (e as { code?: string }).code ?? null;
    } finally {
      this.busy = false;
    }
  }
}
