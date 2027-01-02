import { usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

/** The product's name as the server configures it (`APP_NAME`), for the text a page says about itself. */
export function useAppName() {
    const page = usePage();
    const appName = computed(() => page.props.appName);

    return {
        appName,
        /** Text kept where a page cannot reach the props writes `{app}` for the name. */
        nameApp: (text: string) => text.replaceAll('{app}', appName.value),
    };
}
