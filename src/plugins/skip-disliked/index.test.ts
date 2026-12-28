import { describe, expect, it } from "vitest";
import type { LikeStatus } from "../../shared/types";
import { MAX_SKIPS_IN_A_ROW, SETTLE_LOOKS, Skipper } from "./index";

/** Looks until a rating counts even if the last track had the same. */
function settle(skipper: Skipper, videoId: string, status: LikeStatus): boolean {
  return Array.from({ length: SETTLE_LOOKS }, () => skipper.check(videoId, status)).includes(true);
}

describe("Skipper", () => {
  it("skips a disliked track once", () => {
    const skipper = new Skipper();
    expect(skipper.check("a", "dislike")).toBe(true);
    expect(skipper.check("a", "dislike")).toBe(false);
  });

  it("waits until the rating is known", () => {
    const skipper = new Skipper();
    expect(skipper.check("a", null)).toBe(false);
    expect(skipper.check(null, "dislike")).toBe(false);
    expect(skipper.check("a", "dislike")).toBe(true);
  });

  it("keeps liked and unrated tracks", () => {
    const skipper = new Skipper();
    expect(skipper.check("a", "like")).toBe(false);
    expect(skipper.check("b", "none")).toBe(false);
    // Disliking the playing track does not cut it off; it is skipped the next time it comes up.
    expect(skipper.check("b", "dislike")).toBe(false);
  });

  it("does not take the last track's rating for the next one's", () => {
    const skipper = new Skipper();
    expect(skipper.check("disliked", "dislike")).toBe(true);
    // The thumbs still show the last track.
    expect(skipper.check("good", "dislike")).toBe(false);
    expect(skipper.check("good", "none")).toBe(false);
    // The other way round: a disliked track after one without a rating.
    expect(skipper.check("bad", "none")).toBe(false);
    expect(skipper.check("bad", "dislike")).toBe(true);
  });

  it("stops when everything is disliked, and starts again after a track that was kept", () => {
    const skipper = new Skipper();
    for (let i = 0; i < MAX_SKIPS_IN_A_ROW; i++) expect(settle(skipper, `d${i}`, "dislike")).toBe(true);
    expect(settle(skipper, "one-more", "dislike")).toBe(false);
    expect(skipper.check("kept", "none")).toBe(false);
    expect(skipper.check("again", "dislike")).toBe(true);
  });
});
