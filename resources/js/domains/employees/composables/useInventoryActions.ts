import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';
import type { InventoryAsset } from '../types';

const blank = { code: '', kind: 'laptop', name: '', serial: '' };

/** Adding a thing to the company's inventory, and correcting what it is or where it stands. */
export function useInventoryActions(tenant: string) {
    const adding = ref(false);
    const addition = useForm({ tenant, ...blank });

    function add() {
        addition.post(employeeRoutes.companyAssets, {
            preserveScroll: true,
            onSuccess: () => {
                Object.assign(addition, blank);
                adding.value = false;
            },
        });
    }

    const editing = ref<number | null>(null);
    const change = useForm({ tenant, kind: 'laptop', name: '', serial: '', status: 'available' });

    function startEditing(asset: InventoryAsset) {
        change.kind = asset.kind;
        change.name = asset.name;
        change.serial = asset.serial ?? '';
        change.status = asset.status;
        change.clearErrors();
        editing.value = asset.id;
    }

    function save(id: number) {
        change.put(employeeRoutes.companyAsset(id), {
            preserveScroll: true,
            onSuccess: () => {
                editing.value = null;
            },
        });
    }

    return { adding, addition, add, editing, change, startEditing, save };
}
