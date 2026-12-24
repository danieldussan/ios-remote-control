import { expect, test } from "bun:test";
import { allowed } from "./notices";

test("GPL and AGPL stop the release, LGPL and a permissive choice do not", () => {
  for (const ok of ["MIT", "Apache-2.0", "LGPL-3.0-only", "(MIT OR GPL-2.0-only)", "MIT OR Apache-2.0"]) {
    expect(allowed(ok)).toBe(true);
  }
  for (const bad of ["GPL-3.0-only", "AGPL-3.0", "MIT AND GPL-2.0-or-later", "GPL-2.0 OR AGPL-3.0", ""]) {
    expect(allowed(bad)).toBe(false);
  }
});
