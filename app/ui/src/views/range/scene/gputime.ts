// Asks the graphics card now and then how long it takes for a picture. Asking
// costs next to nothing, but not every card can tell.

/** One in so many pictures. */
const EVERY = 6;

interface Clock {
  TIME_ELAPSED_EXT: number;
  GPU_DISJOINT_EXT: number;
}

export class GpuTime {
  private readonly clock: Clock | null;
  private query: WebGLQuery | null = null;
  private running = false;
  private wait = 0;

  constructor(private readonly gl: WebGL2RenderingContext) {
    this.clock = gl.getExtension('EXT_disjoint_timer_query_webgl2') as Clock | null;
  }
  get works() {
    return this.clock !== null;
  }
  /** Takes the time of the next picture, whenever the last one was. */
  ask() {
    this.wait = EVERY;
  }
  start() {
    if (!this.clock || this.query || ++this.wait < EVERY) return;
    this.wait = 0;
    this.query = this.gl.createQuery();
    if (!this.query) return;
    this.gl.beginQuery(this.clock.TIME_ELAPSED_EXT, this.query);
    this.running = true;
  }
  end() {
    if (!this.running) return;
    this.running = false;
    this.gl.endQuery(this.clock!.TIME_ELAPSED_EXT);
  }
  /** The time of a picture in ms, once it is known. */
  get(): number | null {
    const { gl, query } = this;
    if (!query || this.running || !gl.getQueryParameter(query, gl.QUERY_RESULT_AVAILABLE)) return null;
    this.query = null;
    const ms = (gl.getQueryParameter(query, gl.QUERY_RESULT) as number) / 1e6;
    gl.deleteQuery(query);
    // The card did something else in between, so the number means nothing.
    return gl.getParameter(this.clock!.GPU_DISJOINT_EXT) ? null : ms;
  }
}
