/** A value that is pulled back to where it belongs, and swings a little. */
export class Spring {
  value = 0;
  speed = 0;
  goal = 0;

  /** `rate`: how fast, in swings a second. `calm`: 1 stops without swinging back. */
  constructor(private readonly rate: number, private readonly calm: number) {}

  kick(speed: number) {
    this.speed += speed;
  }
  step(dt: number): number {
    const w = this.rate * Math.PI * 2;
    // Short steps, so that a slow computer gets the same movement.
    for (let left = Math.min(dt, 0.1); left > 1e-6; left -= 1 / 240) {
      const h = Math.min(left, 1 / 240);
      this.speed += ((this.goal - this.value) * w * w - 2 * this.calm * w * this.speed) * h;
      this.value += this.speed * h;
    }
    return this.value;
  }
  rest() {
    this.value = this.goal;
    this.speed = 0;
  }
}

/** Moves a part of the way to a goal, the same at every frame rate. */
export const ease = (from: number, to: number, speed: number, dt: number) => to + (from - to) * Math.exp(-speed * dt);
