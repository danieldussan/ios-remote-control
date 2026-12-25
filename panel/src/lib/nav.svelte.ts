import { viewFromHash, type ViewName } from './nav';

/** The view lives in the hash, so reload and back keep it. */
class Nav {
  view = $state(viewFromHash(location.hash));

  constructor() {
    addEventListener('hashchange', () => (this.view = viewFromHash(location.hash)));
  }

  go(to: ViewName) {
    this.view = to;
    location.hash = to;
  }

  /** For the start view: going back must not land on an empty hash. */
  start(view: ViewName) {
    this.view = view;
    history.replaceState(history.state, '', `#${view}`);
  }
}

export const nav = new Nav();
