import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';
import type { Site } from '../types';
import { locate } from './useLocation';

/** Adding, correcting and archiving sites, and saying who clocks in where. */
export function useSites(tenant: string) {
    /** What is being written: an id, `'new'`, or nothing. */
    const site = ref<number | 'new' | null>(null);
    const siteForm = useForm({
        tenant,
        name: '',
        branch_id: '',
        latitude: '',
        longitude: '',
        radius_m: '100',
        zone: 'wib',
    });

    function startSite(existing?: Site) {
        siteForm.clearErrors();
        located.value = null;
        siteForm.name = existing?.name ?? '';
        siteForm.branch_id = existing?.branch_id?.toString() ?? '';
        siteForm.latitude = existing?.latitude.toString() ?? '';
        siteForm.longitude = existing?.longitude.toString() ?? '';
        siteForm.radius_m = existing?.radius_m.toString() ?? '100';
        siteForm.zone = existing?.zone ?? 'wib';
        site.value = existing?.id ?? 'new';
    }

    function saveSite() {
        const options = { preserveScroll: true, onSuccess: () => (site.value = null) };
        if (typeof site.value === 'number') {
            siteForm.put(attendanceRoutes.site(site.value), options);
        } else {
            siteForm.post(attendanceRoutes.sites, options);
        }
    }

    /** What the device said about where it is, to show beside the fields. */
    const located = ref<string | null>(null);
    const locating = ref(false);

    async function useMyPosition() {
        locating.value = true;
        try {
            const fix = await locate();
            siteForm.latitude = fix.latitude.toFixed(6);
            siteForm.longitude = fix.longitude.toFixed(6);
            located.value = `Posisi terbaca dengan akurasi sekitar ${Math.round(fix.accuracy)} m.`;
        } catch (error) {
            located.value = error instanceof Error ? error.message : 'Lokasi belum bisa dibaca.';
        } finally {
            locating.value = false;
        }
    }

    const assignmentForm = useForm({
        tenant,
        employee_ids: [] as number[],
        site_id: '',
        flexible: false,
        starts_on: '',
    });

    function assign() {
        assignmentForm.post(attendanceRoutes.siteAssignments, {
            preserveScroll: true,
            onSuccess: () => {
                assignmentForm.employee_ids = [];
            },
        });
    }

    const removal = useForm({ tenant });
    const removing = ref<string | null>(null);

    function remove(address: string) {
        removal.delete(address, {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return {
        site,
        siteForm,
        startSite,
        saveSite,
        located,
        locating,
        useMyPosition,
        assignmentForm,
        assign,
        removal,
        removing,
        remove,
    };
}
