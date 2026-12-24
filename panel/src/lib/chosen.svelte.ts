import { agent } from './agent.svelte';
import { pickDevice } from './devices';

const KEY = 'ares.device';

/** Which iPhone this browser is looking at. It never reaches the server. */
class Chosen {
  private id = $state(read());

  get device() {
    return pickDevice(agent.snap.devices, this.id);
  }

  select(id: string) {
    this.id = id;
    try {
      localStorage.setItem(KEY, id);
    } catch {
      // Blocked storage: the choice lasts until the page closes.
    }
  }
}

function read(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

export const chosen = new Chosen();
