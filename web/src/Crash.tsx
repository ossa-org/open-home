import { Component, type ReactNode } from "react";

/** Replaces a broken screen with a way back. */
export class Crash extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) {
      return this.props.children;
    }
    return (
      <main className="welcome welcome-full">
        <p>Something went wrong</p>
        <button type="button" className="push push-main" onClick={() => window.location.assign("/")}>
          Reload
        </button>
      </main>
    );
  }
}
