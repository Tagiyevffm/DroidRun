import { afterEach, describe, expect, it, vi } from "vitest";
import {
  basename,
  formatBytes,
  formatDuration,
  stageLabel,
  statusLabel,
  timeAgo,
} from "./format";

afterEach(() => {
  vi.useRealTimers();
});

describe("formatBytes", () => {
  it("handles empty and invalid values", () => {
    expect(formatBytes(0)).toBe("0 GB");
    expect(formatBytes(Number.NaN)).toBe("0 GB");
    expect(formatBytes(-1)).toBe("0 GB");
  });

  it("selects a readable unit", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(formatBytes(1.5 * 1024 * 1024 * 1024)).toBe("1.5 GB");
  });
});

describe("formatDuration", () => {
  it("formats boot durations and missing values", () => {
    expect(formatDuration(null)).toBe("—");
    expect(formatDuration(0)).toBe("—");
    expect(formatDuration(850)).toBe("850 ms");
    expect(formatDuration(12_300)).toBe("12.3 s");
    expect(formatDuration(125_000)).toBe("2m 5s");
  });
});

describe("basename", () => {
  it("supports Windows and POSIX separators", () => {
    expect(basename("C:\\Apps\\demo.apk")).toBe("demo.apk");
    expect(basename("/home/user/demo.apk")).toBe("demo.apk");
    expect(basename("demo.apk")).toBe("demo.apk");
  });
});

describe("timeAgo", () => {
  it("uses rounded relative time", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-06-01T12:00:00Z"));
    expect(timeAgo(null)).toBe("Never");
    expect(timeAgo("invalid")).toBe("Unknown");
    expect(timeAgo("2026-06-01T11:59:30Z")).toBe("Just now");
    expect(timeAgo("2026-06-01T11:40:00Z")).toBe("20m ago");
    expect(timeAgo("2026-06-01T09:00:00Z")).toBe("3h ago");
    expect(timeAgo("2026-05-29T12:00:00Z")).toBe("3d ago");
  });
});

describe("status labels", () => {
  it("maps runtime and launch states", () => {
    expect(statusLabel("missing")).toBe("Setup required");
    expect(statusLabel("booting")).toBe("Booting Android");
    expect(statusLabel("stopped")).toBe("Stopped");
    expect(stageLabel("starting-runtime")).toBe("Starting Android runtime");
    expect(stageLabel("installing")).toBe("Installing APK");
    expect(stageLabel("custom-stage")).toBe("custom stage");
  });
});
