import { Component, type ReactNode } from "react";

interface Props {
  /** What failed, in the message: "The FX view". */
  what: string;
  /** Left out where trying again is all there is to do. */
  hint?: string;
  action?: { label: string; run(): void };
  children: ReactNode;
}

/**
 * Keeps an error in one screen from emptying the whole window: without this, React
 * removes everything, mutes included. Give it a `key` that changes with the
 * screen, so that going to another one starts afresh.
 */
export class Guard extends Component<Props, { failed: boolean }> {
  override state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  override componentDidCatch(error: unknown) {
    console.error(`${this.props.what} failed:`, error);
  }

  override render() {
    if (!this.state.failed) return this.props.children;
    const { what, hint, action } = this.props;
    return (
      <div className="guard" role="alert">
        <h1>{what} Could Not Be Shown</h1>
        <p>This is a fault in Sidestage. The mixer carries on as it is. {hint}</p>
        <button className="button button-primary" onClick={action?.run ?? (() => this.setState({ failed: false }))}>
          {action?.label ?? "Try Again"}
        </button>
      </div>
    );
  }
}
