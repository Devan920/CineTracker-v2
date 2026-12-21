import { Component, type ErrorInfo, type ReactNode } from "react";

interface ErrorBoundaryProps {
  children: ReactNode;
  fallbackTitle?: string;
  onClose?: () => void;
  resetKey?: string;
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string | null;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { hasError: false, message: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error?.message ? String(error.message) : "Unexpected rendering error.",
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    if (import.meta.env.DEV) {
      // eslint-disable-next-line no-console
      console.error("[CineTracker ErrorBoundary]", error, info.componentStack);
    }
  }

  componentDidUpdate(prevProps: ErrorBoundaryProps): void {
    if (this.state.hasError && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ hasError: false, message: null });
    }
  }

  private handleReset = () => {
    this.setState({ hasError: false, message: null });
    this.props.onClose?.();
  };

  render(): ReactNode {
    if (!this.state.hasError) {
      return this.props.children;
    }

    const title = this.props.fallbackTitle ?? "Could not display details";
    const isSheet = Boolean(this.props.onClose);

    if (isSheet) {
      return (
        <div
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-md sm:items-center sm:p-4"
          onClick={this.handleReset}
          role="dialog"
          aria-modal="true"
          aria-label={title}
        >
          <div
            className="liquid-glass-sheet w-full max-w-lg rounded-t-[24px] px-6 py-7 text-center sm:rounded-[24px] sm:border"
            onClick={(e) => e.stopPropagation()}
          >
            <h2 className="text-[16px] font-semibold text-[#F4F4F5]">{title}</h2>
            <p className="mt-1.5 text-[12px] leading-relaxed text-[#A1A1AA]">
              {this.state.message ?? "Some movie details were incomplete or invalid."}
            </p>
            <button
              type="button"
              onClick={this.handleReset}
              className="mt-5 inline-flex min-h-[40px] items-center justify-center rounded-full bg-[#F4F4F5] px-6 text-[13px] font-semibold text-[#09090B] transition active:scale-[0.97]"
            >
              Close
            </button>
          </div>
        </div>
      );
    }

    return (
      <div className="flex min-h-[100dvh] items-center justify-center bg-[#09090B] px-6 text-center text-[#F4F4F5]">
        <div className="liquid-glass w-full max-w-sm rounded-3xl px-6 py-8">
          <h1 className="text-[17px] font-semibold">{title}</h1>
          <p className="mt-2 text-[12px] leading-relaxed text-[#A1A1AA]">
            {this.state.message ?? "Please tap below to reload the view."}
          </p>
          <button
            type="button"
            onClick={() => this.setState({ hasError: false, message: null })}
            className="mt-5 inline-flex min-h-[40px] items-center justify-center rounded-full bg-[#F4F4F5] px-6 text-[13px] font-semibold text-[#09090B] transition active:scale-[0.97]"
          >
            Reload View
          </button>
        </div>
      </div>
    );
  }
}
