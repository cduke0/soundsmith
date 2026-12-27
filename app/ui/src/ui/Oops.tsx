import { Component, type ReactNode } from 'react';

/** Catches mistakes in a page, so the rest of the window stays usable. */
export class Oops extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <main className="page center" role="alert">
        <h1>Something went wrong here</h1>
        <p className="dim">Your pack is safe. If this keeps happening, please report it with this text:</p>
        <p className="small faint" style={{ userSelect: 'text', maxWidth: 560 }}>{this.state.error.message}</p>
        <button className="btn key" onClick={() => this.setState({ error: null })}>Try again</button>
      </main>
    );
  }
}
