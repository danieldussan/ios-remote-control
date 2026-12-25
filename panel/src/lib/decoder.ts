/**
 * Turns the agent's key pictures of an iPhone's video into JPEG, for as long as the app is
 * open: an open `/ws/decoder` means "I can decode". These are pictures of a private screen:
 * nothing here goes to the console or to storage.
 */

export type Size = { width: number; height: number };
export type Job = { id: number; screen: Size; codec: string; data: Uint8Array<ArrayBuffer> };

/** `u32 id | u16 width | u16 height | u8 n | codec | Annex-B`, big endian; `null` if cut short. */
export function unpack(buffer: ArrayBuffer): Job | null {
  if (buffer.byteLength < 9) return null;
  const view = new DataView(buffer);
  const start = 9 + view.getUint8(8);
  if (buffer.byteLength < start) return null;
  return {
    id: view.getUint32(0),
    screen: { width: view.getUint16(4), height: view.getUint16(6) },
    codec: new TextDecoder().decode(new Uint8Array(buffer, 9, start - 9)),
    data: new Uint8Array(buffer, start)
  };
}

/** `u32 id | JPEG`; the id alone says it cannot be decoded. */
export function pack(id: number, jpeg = new Uint8Array()): Uint8Array<ArrayBuffer> {
  const answer = new Uint8Array(4 + jpeg.length);
  new DataView(answer.buffer).setUint32(0, id);
  answer.set(jpeg, 4);
  return answer;
}

/** The video pads the screen by less than this on either side. */
const PADDING = 64;

/**
 * The part of a frame that is the screen, from its top left corner. A screen that does not
 * fit leaves the frame whole: the agent notices the size and does without it.
 */
export function crop(frame: Size, screen: Size): Size {
  const turned = frame.width > frame.height !== screen.width > screen.height;
  const [width, height] = turned ? [screen.height, screen.width] : [screen.width, screen.height];
  const fits = (side: number, of: number) => side > 0 && side <= of && of - side <= PADDING;
  return fits(width, frame.width) && fits(height, frame.height) ? { width, height } : frame;
}

const QUALITY = 0.9;

async function jpegOf(frame: VideoFrame, { width, height }: Size): Promise<Blob> {
  const canvas =
    typeof OffscreenCanvas === 'undefined'
      ? Object.assign(document.createElement('canvas'), { width, height })
      : new OffscreenCanvas(width, height);
  const context = canvas.getContext('2d') as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
  context.drawImage(frame, 0, 0, width, height, 0, 0, width, height);
  if (!(canvas instanceof HTMLCanvasElement)) return canvas.convertToBlob({ type: 'image/jpeg', quality: QUALITY });
  return new Promise((resolve, reject) =>
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('jpeg'))), 'image/jpeg', QUALITY)
  );
}

/** One key picture, with a decoder of its own. Annex-B, so no `description`. */
async function decode({ codec, data, screen }: Job): Promise<Uint8Array<ArrayBuffer>> {
  let frame: VideoFrame | undefined;
  // `flush` rejects on an error, so the callback has nothing to add.
  const decoder = new VideoDecoder({
    output: (decoded) => {
      frame?.close();
      frame = decoded;
    },
    error: () => {}
  });
  try {
    decoder.configure({ codec, optimizeForLatency: true });
    decoder.decode(new EncodedVideoChunk({ type: 'key', timestamp: 0, data }));
    await decoder.flush();
    if (!frame) throw new Error('no frame');
    const size = crop({ width: frame.displayWidth, height: frame.displayHeight }, screen);
    return new Uint8Array(await (await jpegOf(frame, size)).arrayBuffer());
  } finally {
    frame?.close();
    if (decoder.state !== 'closed') decoder.close();
  }
}

/** As the viewer's page asks. */
const HEVC = 'hev1.1.6.L150.90';
const H264 = 'avc1.640033';
const AGAIN = 60_000;

const supports = async (codec: string) =>
  (await VideoDecoder.isConfigSupported({ codec }).catch(() => null))?.supported === true;

/**
 * `retry` connects now instead of in a while. A decoder that failed stays away for that
 * while all the same: a computer waking up fails once, one that cannot decode always does.
 */
export function startDecoder(): { retry: () => void; stop: () => void } {
  let ws: WebSocket | undefined;
  let timer: ReturnType<typeof setTimeout>;
  let stopped = false;
  let notBefore = 0;
  let hevc: boolean | undefined;

  function connect() {
    if (stopped || ws || hevc === undefined || Date.now() < notBefore) return;
    clearTimeout(timer);
    const proto = location.protocol === 'https:' ? 'wss' : 'ws';
    const socket = new WebSocket(`${proto}://${location.host}/ws/decoder`);
    ws = socket;
    socket.binaryType = 'arraybuffer';
    socket.onopen = () => socket.send(JSON.stringify({ hevc }));
    socket.onmessage = async (message: MessageEvent<ArrayBuffer>) => {
      const job = unpack(message.data);
      if (!job) return;
      try {
        socket.send(pack(job.id, await decode(job)));
      } catch {
        notBefore = Date.now() + AGAIN;
        socket.send(pack(job.id));
      }
    };
    socket.onclose = () => {
      ws = undefined;
      if (!stopped) timer = setTimeout(connect, AGAIN);
    };
  }

  if (typeof VideoDecoder !== 'undefined') {
    void Promise.all([supports(H264), supports(HEVC)]).then(([h264, both]) => {
      if (!h264) return;
      hevc = both;
      connect();
    });
  }

  return {
    retry: connect,
    stop: () => {
      stopped = true;
      clearTimeout(timer);
      ws?.close();
    }
  };
}
