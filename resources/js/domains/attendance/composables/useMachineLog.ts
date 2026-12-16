import { useForm } from '@inertiajs/vue3';
import { computed, reactive, ref, watch } from 'vue';

import { attendanceRoutes } from '../api/routes';
import { emptyChoices, guessChoices, mappingFrom } from '../schemas/logMapping';

/** `layout` is `plain`, `custom`, or a saved profile's id. */
export const PLAIN = 'plain';
export const CUSTOM = 'custom';

/** Uploading a machine's log: as it is, by a saved profile, or by columns picked on a preview. */
export function useMachineLog(tenant: string) {
    const log = useForm({
        tenant,
        site_id: '',
        file: null as File | null,
        layout: PLAIN,
        save_as: '',
    });
    const choices = reactive(emptyChoices());
    const rows = ref<string[][]>([]);
    const columns = computed(() => {
        const width = Math.max(0, ...rows.value.map((row) => row.length));

        return Array.from({ length: width }, (_, at) => ({
            value: String(at),
            label: (choices.header_row && rows.value[0]?.[at]) || `Kolom ${at + 1}`,
        }));
    });
    const ready = computed(() => !!log.file && (log.layout !== CUSTOM || (choices.pin !== '' && choices.date !== '')));

    // Columns picked from one file say nothing about another.
    watch(
        () => log.file,
        () => {
            rows.value = [];
        },
    );

    const reader = useForm({ tenant, file: null as File | null });
    function preview() {
        reader.file = log.file;
        reader.post(attendanceRoutes.machineLogPreviews, {
            preserveScroll: true,
            onSuccess: (page) => {
                rows.value = page.flash.machine_preview?.rows ?? [];
                Object.assign(choices, guessChoices(rows.value));
            },
        });
    }

    function upload() {
        log.transform(({ layout, save_as, ...data }) => ({
            ...data,
            ...(layout === CUSTOM
                ? { mapping: JSON.stringify(mappingFrom(choices, rows.value)), save_as }
                : layout === PLAIN
                  ? {}
                  : { profile_id: layout }),
        })).post(attendanceRoutes.machineLogs, {
            preserveScroll: true,
            onSuccess: () => log.reset('file', 'save_as'),
        });
    }

    const removal = useForm({ tenant });
    const removing = ref(false);
    function removeProfile() {
        removal.delete(attendanceRoutes.machineLogProfile(Number(log.layout)), {
            preserveScroll: true,
            onSuccess: () => {
                log.layout = PLAIN;
            },
            onFinish: () => {
                removing.value = false;
            },
        });
    }

    return { log, choices, rows, columns, ready, reader, preview, upload, removal, removing, removeProfile };
}
