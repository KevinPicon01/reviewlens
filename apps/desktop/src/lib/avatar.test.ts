import { describe, expect, it } from "vitest";
import { avatar } from "./avatar";

describe("avatar", () => {
  it("iniciales del login", () => {
    expect(avatar("maxo2727").initials).toBe("MA");
    expect(avatar("kpicon-a11y").initials).toBe("KA");
    expect(avatar("dependabot[bot]").initials).toBe("DB");
    expect(avatar("").initials).toBe("?");
  });
  it("color estable por persona y distinto entre personas", () => {
    expect(avatar("maxo2727").hue).toBe(avatar("maxo2727").hue);
    expect(avatar("maxo2727").hue).not.toBe(avatar("kpicon-a11y").hue);
    expect(avatar("x").hue).toBeGreaterThanOrEqual(0);
    expect(avatar("x").hue).toBeLessThan(360);
  });
});
