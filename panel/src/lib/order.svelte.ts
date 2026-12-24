/** A decision sent to the desktop app. Only the snapshot says that it happened. */
export class Order {
  waiting = $state(false);
  failed = $state(false);
  private url = '';
  private timer?: ReturnType<typeof setTimeout>;

  send(url: string | null) {
    if (!url) return;
    this.reset();
    this.url = url;
    this.waiting = true;
    location.href = url;
    this.timer = setTimeout(() => {
      this.waiting = false;
      this.failed = true;
    }, 3000);
  }

  retry() {
    this.send(this.url);
  }

  reset() {
    clearTimeout(this.timer);
    this.waiting = this.failed = false;
  }
}
