<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { organizationRoutes } from '../api/routes';
import { localParts, scheduledInstant, timeChoices } from '../schemas/schedule';
import type { Branch, ManagedAnnouncement } from '../types';

const props = defineProps<{
    tenant: string;
    /** The one being rewritten, or none for a new one. */
    one: ManagedAnnouncement | null;
    departments: string[];
    branches: Branch[];
}>();

const emit = defineEmits<{ done: [] }>();

const published = computed(() => props.one?.status === 'published');
const form = useForm({
    tenant: props.tenant,
    title: props.one?.title ?? '',
    body: props.one?.body ?? '',
    audience: props.one?.audience ?? 'company',
    branch_id: props.one?.branch_id ?? null,
    department: props.one?.department ?? '',
    poll_question: props.one?.poll?.question ?? '',
    poll_options: props.one?.poll?.options.join('\n') ?? '',
    attachment: null as File | null,
    remove_attachment: false,
});
const when = ref(localParts(props.one?.publish_at ?? null));
const times = computed(() => timeChoices(when.value.time));
/** Half a choice is not a schedule, and saving it silently as a draft would surprise. */
const halfScheduled = computed(() => Boolean(when.value.date) !== Boolean(when.value.time));

function save() {
    const options = { preserveScroll: true, onSuccess: () => emit('done') };
    // Every save replaces the whole, so what is empty is left out: a multipart form can only send it as text.
    form.transform((data) =>
        Object.fromEntries(
            Object.entries({
                ...data,
                publish_at: published.value ? '' : scheduledInstant(when.value.date, when.value.time),
            }).filter(([, value]) => value !== '' && value !== null && value !== false),
        ),
    );
    if (props.one) {
        form.put(organizationRoutes.announcement(props.one.id), options);
    } else {
        form.post(organizationRoutes.announcements, options);
    }
}

const audiences = [
    { value: 'company', label: 'Seluruh perusahaan' },
    { value: 'branch', label: 'Satu cabang' },
    { value: 'department', label: 'Satu departemen' },
];
const branchChoices = computed(() =>
    props.branches.map((branch) => ({ value: String(branch.id), label: `${branch.name} (${branch.company})` })),
);
const departmentChoices = computed(() => props.departments.map((name) => ({ value: name, label: name })));
const submitLabel = computed(() => {
    if (published.value) {
        return 'Simpan perubahan';
    }

    return when.value.date ? 'Simpan dan jadwalkan' : props.one ? 'Simpan perubahan' : 'Simpan draf';
});
const errors = computed(() => form.errors as Record<string, string | undefined>);
</script>

<template>
    <form class="flex flex-col gap-4 rounded-lg border p-4" @submit.prevent="save">
        <Notice v-if="published" tone="warning">
            Pengumuman ini sudah terbit. Menyimpan perubahan membuat versi baru dan memberi tahu penerima lagi.
        </Notice>
        <FormField id="judul" v-slot="{ describedby, invalid }" label="Judul" :error="form.errors.title" required>
            <Input
                id="judul"
                v-model="form.title"
                maxlength="150"
                :aria-describedby="describedby"
                :aria-invalid="invalid"
            />
        </FormField>
        <FormField id="isi" v-slot="{ describedby, invalid }" label="Isi" :error="form.errors.body" required>
            <Textarea
                id="isi"
                v-model="form.body"
                class="min-h-32"
                maxlength="5000"
                :aria-describedby="describedby"
                :aria-invalid="invalid"
            />
        </FormField>
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField id="penerima" label="Untuk siapa" :error="form.errors.audience" required>
                <OptionSelect id="penerima" v-model="form.audience" class="w-full" :options="audiences" />
            </FormField>
            <FormField
                v-if="form.audience === 'branch'"
                id="cabang"
                label="Cabang"
                :error="form.errors.branch_id"
                required
            >
                <OptionSelect
                    id="cabang"
                    class="w-full"
                    :model-value="form.branch_id === null ? '' : String(form.branch_id)"
                    :options="branchChoices"
                    @update:model-value="form.branch_id = Number($event)"
                />
            </FormField>
            <FormField
                v-if="form.audience === 'department'"
                id="departemen"
                label="Departemen"
                :error="form.errors.department"
                required
            >
                <OptionSelect id="departemen" v-model="form.department" class="w-full" :options="departmentChoices" />
            </FormField>
        </div>

        <FormField
            id="lampiran"
            v-slot="field"
            label="Lampiran"
            hint="Opsional. PDF, JPG, atau PNG, paling besar 5 MB."
            :error="errors.attachment"
        >
            <FilePicker
                id="lampiran"
                v-model="form.attachment"
                accept=".pdf,.jpg,.jpeg,.png"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <div v-if="one?.attachment && !form.attachment" class="flex flex-wrap items-center gap-2 text-sm">
            <span class="break-words text-muted-foreground">
                {{
                    form.remove_attachment
                        ? `${one.attachment} akan dihapus saat disimpan`
                        : `Terlampir: ${one.attachment}`
                }}
            </span>
            <Button type="button" size="sm" variant="ghost" @click="form.remove_attachment = !form.remove_attachment">
                {{ form.remove_attachment ? 'Batal hapus lampiran' : 'Hapus lampiran' }}
            </Button>
        </div>

        <Notice v-if="published">
            Polling tidak bisa diubah setelah terbit, supaya suara yang sudah masuk tetap bermakna.
        </Notice>
        <template v-else>
            <FormField
                id="pertanyaan"
                v-slot="{ describedby, invalid }"
                label="Pertanyaan polling"
                hint="Opsional. Kosongkan bila tidak perlu polling."
                :error="errors.poll_question"
            >
                <Input
                    id="pertanyaan"
                    v-model="form.poll_question"
                    maxlength="200"
                    :aria-describedby="describedby"
                    :aria-invalid="invalid"
                />
            </FormField>
            <FormField
                id="pilihan"
                v-slot="{ describedby, invalid }"
                label="Pilihan jawaban"
                hint="Satu pilihan per baris, 2 sampai 6 pilihan."
                :error="errors.poll_options"
            >
                <Textarea
                    id="pilihan"
                    v-model="form.poll_options"
                    :aria-describedby="describedby"
                    :aria-invalid="invalid"
                />
            </FormField>

            <div class="flex flex-col gap-2" role="group" aria-label="Jadwalkan terbit">
                <p class="text-sm font-medium">Jadwalkan terbit</p>
                <p class="text-sm text-muted-foreground">
                    Opsional. Bila diisi, pengumuman terbit sendiri pada waktu itu menurut jam perangkat Anda.
                </p>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField id="tanggal-terbit" label="Tanggal terbit" :error="errors.publish_at">
                        <DatePicker id="tanggal-terbit" v-model="when.date" />
                    </FormField>
                    <FormField id="jam-terbit" label="Jam terbit">
                        <OptionSelect id="jam-terbit" v-model="when.time" class="w-full" :options="times" />
                    </FormField>
                </div>
                <p v-if="halfScheduled" class="text-sm text-destructive">
                    Isi tanggal dan jam, atau kosongkan keduanya.
                </p>
            </div>
        </template>

        <div class="flex flex-wrap gap-2">
            <Button type="submit" :disabled="form.processing || halfScheduled">
                {{ form.processing ? 'Menyimpan…' : submitLabel }}
            </Button>
            <Button type="button" variant="ghost" @click="emit('done')">Batal</Button>
        </div>
    </form>
</template>
