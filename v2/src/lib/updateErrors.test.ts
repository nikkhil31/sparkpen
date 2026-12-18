import { describe, expect, it } from "vitest";
import { friendlyUpdateError, isLinuxInstallError, isNoPlatformError } from "./updateErrors";

describe("friendlyUpdateError", () => {
  it("explains a manifest with no entry for this platform", () => {
    const e = new Error(
      'None of the fallback platforms `["linux-x86_64-deb", "linux-x86_64"]` were found in the response `platforms` object',
    );
    expect(friendlyUpdateError(e)).toMatch(/not available on this system/);
  });

  it("explains a missing manifest (the release host answers with an error for a missing file)", () => {
    expect(friendlyUpdateError("Could not fetch a valid release JSON from the remote")).toMatch(
      /No update has been published yet/,
    );
    expect(friendlyUpdateError(new Error('{"code":"NoSuchKey"}'))).toMatch(/No update has been published yet/);
  });

  it("leaves real failures alone so their detail stays visible", () => {
    expect(friendlyUpdateError("error sending request for url (offline)")).toBeNull();
    expect(friendlyUpdateError(new Error("signature verification failed"))).toBeNull();
    expect(friendlyUpdateError(undefined)).toBeNull();
  });
});

describe("isNoPlatformError", () => {
  it("matches the real plugin strings", () => {
    expect(
      isNoPlatformError(
        new Error('None of the fallback platforms `["linux-x86_64-deb","linux-x86_64"]` were found in the response'),
      ),
    ).toBe(true);
    expect(isNoPlatformError("the platform linux-x86_64 was not found in the manifest")).toBe(true);
  });
  it("does not match a missing manifest", () => {
    expect(isNoPlatformError("Could not fetch a valid release JSON from the remote")).toBe(false);
  });
});

describe("isLinuxInstallError", () => {
  it("matches a cancelled prompt and a failed install", () => {
    expect(isLinuxInstallError(new Error("Authentication failed or was cancelled"))).toBe(true);
    expect(isLinuxInstallError("Failed to install .deb package: dpkg exited 1")).toBe(true);
    expect(isLinuxInstallError("Failed to install package")).toBe(true);
  });
  it("ignores other failures", () => {
    expect(isLinuxInstallError("error sending request (offline)")).toBe(false);
  });
});
