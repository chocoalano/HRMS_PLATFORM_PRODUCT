import { readonly, ref } from 'vue';

export type Theme = 'light' | 'dark' | 'system';

// The script in `resources/views/app.html` reads the same key before the page is painted.
const key = 'theme';

/** Storage may be blocked: the choice then lasts until the page is left. */
function stored(): Theme {
    try {
        const value = localStorage.getItem(key);

        return value === 'light' || value === 'dark' ? value : 'system';
    } catch {
        return 'system';
    }
}

const theme = ref<Theme>(typeof window === 'undefined' ? 'system' : stored());

function apply() {
    const dark =
        theme.value === 'dark' || (theme.value === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);

    document.documentElement.classList.toggle('dark', dark);
}

function choose(value: unknown) {
    if (value !== 'light' && value !== 'dark' && value !== 'system') {
        return;
    }
    theme.value = value;
    try {
        if (value === 'system') {
            localStorage.removeItem(key);
        } else {
            localStorage.setItem(key, value);
        }
    } catch {
        // See `stored`.
    }
    apply();
}

/** Follows the operating system, and a choice made in another tab. */
export function watchTheme() {
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', apply);
    addEventListener('storage', () => {
        theme.value = stored();
        apply();
    });
}

export function useTheme() {
    return { theme: readonly(theme), choose };
}
