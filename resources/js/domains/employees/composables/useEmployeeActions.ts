import { useForm } from '@inertiajs/vue3';
import { ref, watch } from 'vue';

import { employeeRoutes } from '../api/routes';

/** What can be done to many employees from the list. `rows` are the ids on screen. */
export function useEmployeeListActions(tenant: string, rows: () => number[]) {
    const selected = ref<number[]>([]);
    // A tick means a row on screen: another page or filter starts over.
    watch(
        () => rows().join(),
        () => {
            selected.value = [];
        },
    );

    const retry = useForm({ tenant });

    function revokeAgain() {
        retry.post(employeeRoutes.revocations, { preserveScroll: true });
    }

    const invitation = useForm({ tenant, employees: [] as number[], all: false });
    const confirmingEveryone = ref(false);

    function invite(everyone: boolean) {
        invitation.all = everyone;
        invitation.employees = everyone ? [] : selected.value;
        invitation.post(employeeRoutes.invitations, {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => {
                selected.value = [];
            },
            onFinish: () => {
                confirmingEveryone.value = false;
            },
        });
    }

    return { selected, retry, revokeAgain, invitation, confirmingEveryone, invite };
}

/** What can be done to one employee from their page. `id` is read when the action runs. */
export function useEmployeeActions(tenant: string, id: () => number) {
    const removal = useForm({ tenant, reason: '' });
    const confirmingRemoval = ref(false);
    const unlinking = useForm({ tenant });
    const confirmingUnlink = ref(false);
    const linking = useForm({ tenant, user_id: null as number | null });
    const confirmingLink = ref(false);
    const granting = useForm({ tenant });
    const revoking = useForm({ tenant });
    const confirmingRevoke = ref(false);

    function destroy() {
        removal.delete(employeeRoutes.show(id()), {
            preserveScroll: true,
            // A refused one keeps the dialog open, to say why where the reason is typed.
            onSuccess: () => {
                confirmingRemoval.value = false;
            },
        });
    }

    function unlink() {
        unlinking.delete(employeeRoutes.account(id()), {
            preserveScroll: true,
            onFinish: () => {
                confirmingUnlink.value = false;
            },
        });
    }

    function link(userId: number) {
        linking.user_id = userId;
        linking.put(employeeRoutes.account(id()), {
            preserveScroll: true,
            onFinish: () => {
                confirmingLink.value = false;
            },
        });
    }

    function grant() {
        granting.post(employeeRoutes.access(id()), { preserveScroll: true });
    }

    function revoke() {
        revoking.delete(employeeRoutes.access(id()), {
            preserveScroll: true,
            onFinish: () => {
                confirmingRevoke.value = false;
            },
        });
    }

    return {
        removal,
        confirmingRemoval,
        destroy,
        unlinking,
        confirmingUnlink,
        unlink,
        linking,
        confirmingLink,
        link,
        granting,
        grant,
        revoking,
        confirmingRevoke,
        revoke,
    };
}
