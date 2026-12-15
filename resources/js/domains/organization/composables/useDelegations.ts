import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { organizationRoutes } from '../api/routes';

/** Handing a manager's approvals to someone for a while, and taking them back. */
export function useDelegations(tenant: string, manager?: number) {
    const own = manager?.toString() ?? '';
    const delegationForm = useForm({
        tenant,
        manager_id: own,
        delegate_id: '',
        starts_on: '',
        ends_on: '',
        reason: '',
    });

    function delegate() {
        delegationForm.post(organizationRoutes.delegations, {
            preserveScroll: true,
            onSuccess: () => {
                delegationForm.manager_id = own;
                delegationForm.delegate_id = '';
                delegationForm.starts_on = '';
                delegationForm.ends_on = '';
                delegationForm.reason = '';
            },
        });
    }

    const revocation = useForm({ tenant });
    const revoking = ref<number | null>(null);

    function revoke(id: number) {
        revocation.delete(organizationRoutes.delegation(id), {
            preserveScroll: true,
            onFinish: () => {
                revoking.value = null;
            },
        });
    }

    return { delegationForm, delegate, revocation, revoking, revoke };
}
