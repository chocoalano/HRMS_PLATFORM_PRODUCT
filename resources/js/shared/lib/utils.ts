export { cn } from 'cn';

export const initials = (name: string) =>
    name
        .split(/\s+/)
        .slice(0, 2)
        .map((word) => word.charAt(0).toUpperCase())
        .join('');

/** The paginator's links are absolute; visit them on whatever address the app was opened at. */
export function relativeUrl(url: string): string {
    const parsed = new URL(url, window.location.href);

    return `${parsed.pathname}${parsed.search}`;
}
