// Counts how long the playing track is actually heard.

export interface Heard {
  videoId: string;
  title: string;
  artist: string;
  /** Heard since the last report. */
  seconds: number;
  /** Whether it counts as played with this report: once each time it plays. */
  play: boolean;
  day: string;
}

type Track = Pick<Heard, "videoId" | "title" | "artist">;

/** Heard this long, a track counts as played. */
const PLAY_SECONDS = 30;

/** The local day, as the statistics keep it: `YYYY-MM-DD`. */
export function localDay(date: Date): string {
  const pad = (n: number): string => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** The last `count` local days up to `today`, oldest first. */
export function lastDays(today: Date, count: number): string[] {
  return Array.from({ length: count }, (_, i) => {
    const day = new Date(today);
    day.setDate(today.getDate() - (count - 1 - i));
    return localDay(day);
  });
}

/** The track that plays and how many seconds of it were heard so far. */
export class Listening {
  private current: Track | null = null;
  private seconds = 0;
  /** How much of `seconds` was reported, and whether the play was. */
  private reported = 0;
  private counted = false;

  /** A new track starts: returns what was heard of the one before, if anything. */
  start(track: Track | null, now: Date): Heard | null {
    const done = this.report(now);
    this.current = track;
    this.restart();
    return done;
  }

  /** One more second heard, if something plays. */
  tick(playing: boolean): void {
    if (playing && this.current) this.seconds += 1;
  }

  /** What was heard of the current track since the last report. The track goes on. */
  report(now: Date): Heard | null {
    const seconds = this.seconds - this.reported;
    if (!this.current || seconds <= 0) return null;
    const play = !this.counted && this.seconds >= PLAY_SECONDS;
    this.reported = this.seconds;
    this.counted ||= play;
    return { ...this.current, seconds, play, day: localDay(now) };
  }

  /** Counts the current track from zero again. */
  restart(): void {
    this.seconds = 0;
    this.reported = 0;
    this.counted = false;
  }
}
