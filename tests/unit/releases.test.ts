import { expect, test } from "vitest";
import { rateDeadline } from "../../src/services/releases";
const now = 1800000000000;
test("primary GitHub limit uses the UTC reset even when Retry-After is shorter", () => {
  const headers = {
    "x-ratelimit-remaining": "0",
    "x-ratelimit-reset": "1800000360",
    "retry-after": "30",
  };
  for (const status of [200, 403, 429])
    expect(rateDeadline(new Response(null, { status, headers }), now)).toBe(
      now + 360000,
    );
});
test("secondary limit uses Retry-After seconds or date, with a fallback", () => {
  for (const value of ["90", new Date(now + 90000).toUTCString()]) {
    const headers = {
      "retry-after": value,
      "x-ratelimit-remaining": "11",
      "x-ratelimit-reset": "1800000360",
    };
    expect(
      rateDeadline(new Response(null, { status: 429, headers }), now),
    ).toBe(now + 90000);
  }
  expect(rateDeadline(new Response(null, { status: 429 }), now)).toBe(
    now + 300000,
  );
  expect(rateDeadline(new Response(null, { status: 503 }), now)).toBe(0);
});

test("an ordinary repository access error does not pause other projects", () => {
  const headers = {
    "x-ratelimit-remaining": "38",
    "x-ratelimit-reset": "1800000360",
  };
  expect(rateDeadline(new Response(null, { status: 403, headers }), now)).toBe(
    0,
  );
});
