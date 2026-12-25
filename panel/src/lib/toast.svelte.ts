class Toast {
  text = $state('');
  error = $state(false);
  private timer?: ReturnType<typeof setTimeout>;

  show(text: string, error = false) {
    clearTimeout(this.timer);
    this.text = text;
    this.error = error;
    this.timer = setTimeout(() => (this.text = ''), error ? 5000 : 2000);
  }
}

export const toast = new Toast();
