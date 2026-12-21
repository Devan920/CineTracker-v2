import { Tv } from "lucide-react";

/**
 * Minimal liquid-glass placeholder for the OTT Releases section.
 * Backend `public.ott_releases` storage, scrapers, and client helpers remain intact
 * so live OTT listings can be re-enabled in a future update.
 */
export function OttReleasesSection() {
  return (
    <section aria-label="OTT Releases" className="space-y-2.5">
      <div className="flex items-center justify-between px-0.5">
        <h2 className="text-[13px] font-semibold tracking-[-0.01em] text-[#F4F4F5]">
          OTT Releases
        </h2>
        <span className="inline-flex items-center rounded-full border border-white/[0.12] bg-white/[0.06] px-2.5 py-0.5 text-[10px] font-semibold text-zinc-200">
          Coming Soon
        </span>
      </div>

      <div className="liquid-glass-card flex items-center gap-3.5 rounded-2xl px-4 py-4">
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-white/[0.1] bg-white/[0.05] text-zinc-200">
          <Tv className="h-5 w-5" />
        </div>
        <div className="min-w-0">
          <p className="text-[13px] font-semibold text-[#F4F4F5]">Coming Soon</p>
          <p className="mt-0.5 text-[11px] leading-snug text-[#A1A1AA]">
            Live OTT release tracking is coming in a future update.
          </p>
        </div>
      </div>
    </section>
  );
}
