<script setup lang="ts">
import { ArchiveIcon, Building2Icon, PencilIcon, PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { organizationRoutes } from '../../api/routes';
import { useStructureActions } from '../../composables/useStructureActions';
import type { Branch, Colleague, Department, Position } from '../../types';

const props = defineProps<{
    tenant: string;
    departments: Department[];
    positions: Position[];
    /** The platform's branches, shown for reference. */
    branches: Branch[];
    /** Those still working here, to name as a department's head. */
    people: Colleague[];
    can: { manage: boolean };
}>();

const {
    department,
    departmentForm,
    startDepartment,
    saveDepartment,
    position,
    positionForm,
    startPosition,
    savePosition,
    removal,
    removing,
    archive,
} = useStructureActions(props.tenant);

/** The departments as a tree, each after its parent, with how deep it sits. */
const tree = computed(() => {
    const rows: { department: Department; depth: number }[] = [];
    const walk = (parent: number | null, depth: number) => {
        for (const one of props.departments.filter((candidate) => candidate.parent_id === parent)) {
            rows.push({ department: one, depth });
            walk(one.id, depth + 1);
        }
    };
    walk(null, 0);

    return rows;
});

const departmentName = (id: number | null) => props.departments.find((one) => one.id === id)?.name ?? '—';

const parents = computed(() => [
    { value: '', label: 'Tidak ada (paling atas)' },
    ...props.departments
        .filter((one) => one.id !== department.value)
        .map((one) => ({ value: one.id.toString(), label: one.name })),
]);

const heads = computed(() => [
    { value: '', label: 'Belum ditentukan' },
    ...props.people.map((one) => ({ value: one.id.toString(), label: `${one.name} (${one.number})` })),
]);

const headName = (id: number | null) => {
    if (id === null) return 'Belum ada kepala';
    const head = props.people.find((one) => one.id === id);

    return head ? `Kepala: ${head.name}` : 'Kepala tidak aktif atau di cabang lain';
};

const homes = computed(() => [
    { value: '', label: 'Lintas departemen' },
    ...props.departments.map((one) => ({ value: one.id.toString(), label: one.name })),
]);

/** Why the last archive was refused. */
const refused = computed(() => {
    const errors = removal.errors as Record<string, string | undefined>;

    return errors.department ?? errors.position;
});

const guide = {
    id: 'struktur-organisasi',
    tour: [
        {
            target: 'departemen',
            title: 'Departemen',
            text: 'Daftar departemen perusahaan. Departemen bisa berada di bawah departemen lain.',
        },
        { target: 'tambah-departemen', title: 'Tambah departemen', text: 'Buat departemen baru dari sini.' },
        { target: 'jabatan', title: 'Jabatan', text: 'Jabatan yang dipakai pada data karyawan, beserta kuotanya.' },
        { target: 'tambah-jabatan', title: 'Tambah jabatan', text: 'Buat jabatan baru dari sini.' },
    ],
    steps: [
        'Buat departemen dan jabatan yang dipakai perusahaan. Departemen bisa berada di bawah departemen lain.',
        'Setelah struktur ada, departemen dan jabatan karyawan yang sudah terisi hanya berubah lewat perubahan kerja yang disetujui.',
        'Ganti nama di sini ikut mengganti nama pada data karyawan, sasaran pengumuman, aturan pelatihan, dan siklus kinerja yang masih berjalan.',
        'Kepala departemen dipakai bila aturan persetujuan cuti atau lembur memintanya.',
        'Yang masih dipakai tidak bisa diarsipkan.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Struktur organisasi"
        description="Departemen, jabatan, dan cabang tempat bekerja."
    />

    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <div class="grid items-start gap-6 xl:grid-cols-2">
        <Card data-tour="departemen">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Departemen</h2>
                <Button
                    data-tour="tambah-departemen"
                    v-if="can.manage && department === null"
                    size="sm"
                    @click="startDepartment()"
                >
                    <PlusIcon aria-hidden="true" />
                    Tambah departemen
                </Button>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <form
                    v-if="department !== null"
                    novalidate
                    class="flex flex-col gap-4 rounded-lg border p-4"
                    @submit.prevent="saveDepartment"
                >
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="department-code"
                            v-slot="field"
                            label="Kode departemen"
                            :error="departmentForm.errors.code"
                            required
                        >
                            <Input
                                id="department-code"
                                v-model="departmentForm.code"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="department-name"
                            v-slot="field"
                            label="Nama departemen"
                            :error="departmentForm.errors.name"
                            required
                        >
                            <Input
                                id="department-name"
                                v-model="departmentForm.name"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField
                        id="department-parent"
                        v-slot="field"
                        label="Berada di bawah"
                        :error="departmentForm.errors.parent_id"
                    >
                        <OptionSelect
                            id="department-parent"
                            v-model="departmentForm.parent_id"
                            class="w-full"
                            :options="parents"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="department-head"
                        v-slot="field"
                        label="Kepala departemen"
                        hint="Diminta menyetujui setelah atasan bila aturan persetujuan memilihnya."
                        :error="departmentForm.errors.head_employee_id"
                    >
                        <OptionSelect
                            id="department-head"
                            v-model="departmentForm.head_employee_id"
                            class="w-full"
                            :options="heads"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="departmentForm.processing">
                            {{ departmentForm.processing ? 'Menyimpan…' : 'Simpan departemen' }}
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            :disabled="departmentForm.processing"
                            @click="department = null"
                        >
                            Tidak jadi
                        </Button>
                    </div>
                </form>

                <Empty v-if="!departments.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><Building2Icon /></EmptyMedia>
                        <EmptyTitle>Belum ada departemen</EmptyTitle>
                        <EmptyDescription>
                            {{
                                can.manage
                                    ? 'Tambahkan departemen paling atas lebih dulu, lalu yang di bawahnya.'
                                    : 'HR yang boleh mengubah data belum menambahkan departemen.'
                            }}
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li
                        v-for="row in tree"
                        :key="row.department.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-2"
                        :style="{ paddingInlineStart: `${row.depth * 1.5}rem` }"
                    >
                        <div class="flex min-w-0 flex-wrap items-center gap-2">
                            <span class="font-medium break-words">{{ row.department.name }}</span>
                            <Badge variant="outline">{{ row.department.code }}</Badge>
                            <span class="text-sm text-muted-foreground">{{ row.department.people }} orang</span>
                            <span class="text-sm text-muted-foreground">
                                {{ headName(row.department.head_employee_id) }}
                            </span>
                        </div>
                        <div v-if="can.manage" class="flex gap-1">
                            <Button
                                variant="ghost"
                                size="sm"
                                :aria-label="`Ubah ${row.department.name}`"
                                @click="startDepartment(row.department)"
                            >
                                <PencilIcon aria-hidden="true" />
                            </Button>
                            <ConfirmDialog
                                :open="removing === `d${row.department.id}`"
                                title="Arsipkan departemen ini?"
                                :description="`${row.department.name} tidak bisa dipilih lagi. Riwayat yang menyebutnya tetap ada.`"
                                confirm-label="Arsipkan"
                                destructive
                                :processing="removal.processing"
                                @update:open="removing = $event ? `d${row.department.id}` : null"
                                @confirm="archive(organizationRoutes.department(row.department.id))"
                            >
                                <template #trigger>
                                    <Button variant="ghost" size="sm" :aria-label="`Arsipkan ${row.department.name}`">
                                        <ArchiveIcon aria-hidden="true" />
                                    </Button>
                                </template>
                            </ConfirmDialog>
                        </div>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="jabatan">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Jabatan</h2>
                <Button
                    data-tour="tambah-jabatan"
                    v-if="can.manage && position === null"
                    size="sm"
                    @click="startPosition()"
                >
                    <PlusIcon aria-hidden="true" />
                    Tambah jabatan
                </Button>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <form
                    v-if="position !== null"
                    novalidate
                    class="flex flex-col gap-4 rounded-lg border p-4"
                    @submit.prevent="savePosition"
                >
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="position-code"
                            v-slot="field"
                            label="Kode jabatan"
                            :error="positionForm.errors.code"
                            required
                        >
                            <Input
                                id="position-code"
                                v-model="positionForm.code"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="position-title"
                            v-slot="field"
                            label="Nama jabatan"
                            :error="positionForm.errors.title"
                            required
                        >
                            <Input
                                id="position-title"
                                v-model="positionForm.title"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="position-level"
                            v-slot="field"
                            label="Tingkat"
                            hint="1 paling bawah, makin besar makin senior."
                            :error="positionForm.errors.level"
                            required
                        >
                            <Input
                                id="position-level"
                                v-model="positionForm.level"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="position-quota"
                            v-slot="field"
                            label="Kuota orang"
                            hint="Kosongkan bila tidak direncanakan."
                            :error="positionForm.errors.quota"
                        >
                            <Input
                                id="position-quota"
                                v-model="positionForm.quota"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField
                        id="position-department"
                        v-slot="field"
                        label="Departemen"
                        :error="positionForm.errors.department_id"
                    >
                        <OptionSelect
                            id="position-department"
                            v-model="positionForm.department_id"
                            class="w-full"
                            :options="homes"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="positionForm.processing">
                            {{ positionForm.processing ? 'Menyimpan…' : 'Simpan jabatan' }}
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            :disabled="positionForm.processing"
                            @click="position = null"
                        >
                            Tidak jadi
                        </Button>
                    </div>
                </form>

                <Empty v-if="!positions.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><Building2Icon /></EmptyMedia>
                        <EmptyTitle>Belum ada jabatan</EmptyTitle>
                        <EmptyDescription>
                            {{
                                can.manage
                                    ? 'Tambahkan jabatan beserta tingkatnya.'
                                    : 'HR yang boleh mengubah data belum menambahkan jabatan.'
                            }}
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Jabatan</TableHead>
                            <TableHead>Tingkat</TableHead>
                            <TableHead>Departemen</TableHead>
                            <TableHead>Terisi</TableHead>
                            <TableHead v-if="can.manage"><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in positions" :key="one.id">
                            <TableCell>
                                <span class="font-medium">{{ one.title }}</span>
                                <span class="block text-xs text-muted-foreground">{{ one.code }}</span>
                            </TableCell>
                            <TableCell>{{ one.level }}</TableCell>
                            <TableCell>{{ departmentName(one.department_id) }}</TableCell>
                            <TableCell>{{
                                one.quota === null ? one.people : `${one.people} / ${one.quota}`
                            }}</TableCell>
                            <TableCell v-if="can.manage" class="text-right whitespace-nowrap">
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    :aria-label="`Ubah ${one.title}`"
                                    @click="startPosition(one)"
                                >
                                    <PencilIcon aria-hidden="true" />
                                </Button>
                                <ConfirmDialog
                                    :open="removing === `p${one.id}`"
                                    title="Arsipkan jabatan ini?"
                                    :description="`${one.title} tidak bisa dipilih lagi. Riwayat yang menyebutnya tetap ada.`"
                                    confirm-label="Arsipkan"
                                    destructive
                                    :processing="removal.processing"
                                    @update:open="removing = $event ? `p${one.id}` : null"
                                    @confirm="archive(organizationRoutes.position(one.id))"
                                >
                                    <template #trigger>
                                        <Button variant="ghost" size="sm" :aria-label="`Arsipkan ${one.title}`">
                                            <ArchiveIcon aria-hidden="true" />
                                        </Button>
                                    </template>
                                </ConfirmDialog>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card class="xl:col-span-2">
            <CardHeader>
                <h2 class="text-base font-medium">Perusahaan dan cabang</h2>
                <p class="text-sm text-muted-foreground">Dikelola di konsol platform. Di sini hanya untuk dibaca.</p>
            </CardHeader>
            <CardContent>
                <p v-if="!branches.length" class="text-sm text-muted-foreground">
                    Belum ada cabang. Tambahkan di konsol platform agar bisa dipilih pada perubahan kerja.
                </p>
                <ul v-else class="flex flex-wrap gap-2">
                    <li v-for="branch in branches" :key="branch.id">
                        <Badge variant="secondary">{{ branch.company }} — {{ branch.name }}</Badge>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
