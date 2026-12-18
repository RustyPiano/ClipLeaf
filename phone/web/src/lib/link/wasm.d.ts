declare module '*pkg/clipleaf_phone.js' {
  export default function init(): Promise<unknown>;
  export function connect(
    hash: string,
    phone: string,
    credential: string | undefined,
    cancel: Promise<void>
  ): Promise<Session>;
  export interface Session {
    readonly computer: string;
    readonly credential: string;
    open(signal: boolean): Promise<Link>;
    closed(): Promise<string>;
    close(end: boolean): void;
  }
  export interface Link {
    read(length: number): Promise<Uint8Array>;
    write(bytes: Uint8Array): Promise<void>;
    free(): void;
  }
}
