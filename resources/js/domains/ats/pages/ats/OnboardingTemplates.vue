<script setup lang="ts">
import { PencilIcon, PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { onboardingRoutes } from '../../api/onboarding';
import TemplateDialog from '../../components/TemplateDialog.vue';
import { useTemplates } from '../../composables/useOnboarding';
import { blankItem, dueSentence, taskGroupLabels } from '../../schemas/onboarding';
import type { Assignee, Template } from '../../types/onboarding';

const props = defineProps<{
    tenant: string;
    templates: Template[];
    departments: { id: number; name: string }[];
    assignees: Assignee[];
}>();

const editor = useTemplates(props.tenant);
const removing = ref<Template | null>(null);
const asking = computed({ get: () => removing.value !== null, set: (now) => !now && (removing.value = null) });
const hasUsual = computed(() => props.templates.some((one) => one.id !== null && one.department_id === null));

const departmentName = (id: number | null) =>
    id === null ? 'Umum' : (props.departments.find((one) => one.id === id)?.name ?? 'Departemen terhapus');

/** A new template starts from the general one, so that HR edits rather than retypes. */
function start() {
    const usual = props.templates.find((one) => one.department_id === null);
    editor.open({
        id: null,
        department_id: hasUsual.value ? (props.departments[0]?.id ?? null) : null,
        name: '',
        items: usual?.items ?? [blankItem()],
    });
}

function remove() {
    const id = removing.value?.id;
    if (id) editor.remove(id, () => (removing.value = null));
}

const guide = {
    id: 'ats-onboarding-templates',
    tour: [
        { target: 'baru', title: 'Templat baru', text: 'Buat daftar tugas untuk satu departemen atau untuk umum.' },
        {
            target: 'daftar',
            title: 'Templat tersimpan',
            text: 'Templat departemen dipakai lebih dulu; sisanya memakai templat umum.',
        },
    ],
    steps: [
        'Atur judul, kelompok, tenggat terhadap hari pertama, penanggung jawab, bukti, dan urutan antartugas.',
        'Penanggung jawab hanya bisa dipilih dari yang berizin mengerjakan onboarding. Atur di Kelola akses.',
        'Perubahan berlaku untuk konversi berikutnya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Templat onboarding"
        description="Tugas yang dibuat saat kandidat menjadi karyawan."
        :back="{ href: onboardingRoutes.board, label: 'Onboarding' }"
    >
        <template #actions>
            <Button data-tour="baru" @click="start">
                <PlusIcon aria-hidden="true" />
                Templat baru
            </Button>
        </template>
    </PageHeader>

    <div data-tour="daftar" class="flex flex-col gap-4">
        <Card v-for="one in templates" :key="one.id ?? 'usual'">
            <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
                <span class="flex min-w-0 flex-wrap items-center gap-2">
                    <h2 class="text-base font-medium break-words">{{ one.name }}</h2>
                    <Badge variant="outline">{{ departmentName(one.department_id) }}</Badge>
                    <Badge v-if="one.id === null" variant="secondary">Bawaan</Badge>
                </span>
                <span class="flex items-center gap-2">
                    <Button variant="outline" size="sm" :aria-label="`Ubah ${one.name}`" @click="editor.open(one)">
                        <PencilIcon aria-hidden="true" />
                        Ubah
                    </Button>
                    <Button
                        v-if="one.id !== null"
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="`Hapus ${one.name}`"
                        @click="removing = one"
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </span>
            </CardHeader>
            <CardContent>
                <ol class="list-decimal divide-y pl-5 text-sm">
                    <li v-for="(item, at) in one.items" :key="at" class="py-2">
                        <span class="font-medium break-words">{{ item.title }}</span>
                        <span class="block break-words text-muted-foreground">
                            {{ taskGroupLabels[item.group] }} · {{ dueSentence(item.due_days) }}
                            <template v-if="item.requires_evidence"> · perlu bukti</template>
                            <template v-if="item.depends_on.length">
                                · setelah {{ item.depends_on.join(', ') }}</template
                            >
                        </span>
                    </li>
                </ol>
            </CardContent>
        </Card>
    </div>

    <TemplateDialog :templates="editor" :departments="departments" :assignees="assignees" />

    <ConfirmDialog
        v-model:open="asking"
        title="Hapus templat?"
        :description="`${removing?.name} tidak dipakai lagi. Tugas yang sudah dibuat tetap ada.`"
        confirm-label="Hapus templat"
        destructive
        @confirm="remove"
    />
</template>
