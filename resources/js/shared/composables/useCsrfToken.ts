import { onMounted, ref } from 'vue';

/** The token changes only when someone signs in or out, and both load the whole page again. */
export function useCsrfToken() {
    const token = ref('');
    onMounted(() => {
        token.value = document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '';
    });

    return token;
}
