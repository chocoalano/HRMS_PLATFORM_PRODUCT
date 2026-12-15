import { router, usePage } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { sharedRoutes } from '@/shared/api/routes';
import type { Permission } from '@/shared/types';

/** Where the signed-in person works and what they may do there, as the server says. */
export function useWorkspace() {
    const page = usePage();
    /** The tenant being switched to, until the server has answered. */
    const choosing = ref<string | null>(null);

    return {
        tenant: computed(() => page.props.auth.tenant),
        tenants: computed(() => page.props.auth.tenants),
        choosing,
        choose(id: string) {
            router.post(
                sharedRoutes.workspace,
                { tenant: id },
                {
                    onStart: () => {
                        choosing.value = id;
                    },
                    onFinish: () => {
                        choosing.value = null;
                    },
                },
            );
        },
        can: (permission: Permission) => page.props.auth.can[permission],
    };
}
