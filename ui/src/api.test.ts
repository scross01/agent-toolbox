import { describe, expect, it } from "vitest";
import { takeToken } from "./api";

describe("takeToken", () => {
  it("reads this run's token out of the fragment", () => {
    expect(takeToken("#token=abc")).toBe("abc");
    expect(takeToken("#x=1&token=abc")).toBe("abc");
  });

  it("has no token when the fragment carries none", () => {
    expect(takeToken("")).toBeNull();
    expect(takeToken("#other=1")).toBeNull();
  });
});
