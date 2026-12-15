<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import {
    ChevronDownIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    DownloadIcon,
    MailIcon,
    PlusIcon,
    SearchIcon,
    UploadIcon,
    UsersIcon,
} from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import { employeeRoutes } from '../../api/routes';
import EmployeeStats from '../../components/EmployeeStats.vue';
import ExportForm from '../../components/ExportForm.vue';
import EmployeeTable from '../../components/EmployeeTable.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Toolbar from '@/shared/components/layout/Toolbar.vue';
import { Button } from '@/shared/components/ui/button';
import { Card } from '@/shared/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/shared/components/ui/dialog';
import {
    Empty,
    EmptyContent,
    EmptyDescription,
    EmptyHeader,
    EmptyMedia,
    EmptyTitle,
} from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { usePagination } from '@/shared/composables/usePagination';
import { formatNumber } from '@/shared/lib/format';
import { relativeUrl } from '@/shared/lib/utils';
import type { Choice, Paginator } from '@/shared/types';
import { useEmployeeListActions } from '../../composables/useEmployeeActions';
import { EVERY_STATUS, useEmployeeFilters } from '../../composables/useEmployeeFilters';
import type { EmployeeFilters, EmployeeStatus, ListedEmployee, StatusCounts } from '../../types';

const props = defineProps<{
    tenant: string;
    employees: Paginator<ListedEmployee>;
    filters: EmployeeFilters;
    counts: StatusCounts;
    statuses: Choice<EmployeeStatus>[];
    /** Deleted employees whose access is not yet taken away. */
    unrevoked: { email: string; message: string | null }[];
    can: { create: boolean; update: boolean; delete: boolean; invite: boolean };
}>();

const page = usePage();
const allowed = computed(() => page.props.auth.can);
const accessError = computed(() => page.props.errors.access);

const { q, status, department, filtered, apply, search, filterDepartment, filterStatus, clearFilters, exportFilters } =
    useEmployeeFilters(() => props.filters);
const { selected, retry, revokeAgain, invitation, confirmingEveryone, invite } = useEmployeeListActions(
    props.tenant,
    () => props.employees.data.map((employee) => employee.id),
);
const { isEdge, pageLabel, last } = usePagination(() => props.employees.links);

const tabs = computed(() => [
    { value: EVERY_STATUS, label: 'Semua', count: props.counts.all },
    ...props.statuses.map((choice) => ({ ...choice, count: props.counts[choice.value] })),
]);

const guide = computed(() => ({
    id: 'karyawan',
    tour: [
        { target: 'tambah', title: 'Tambah karyawan', text: 'Masukkan satu orang beserta data pekerjaannya.' },
        { target: 'impor', title: 'Impor', text: 'Banyak orang sekaligus dari file Excel atau CSV.' },
        {
            target: 'ekspor',
            title: 'Ekspor',
            text: 'Unduh daftar sesuai saringan yang aktif; pilih hanya kolom yang diperlukan.',
        },
        { target: 'undang', title: 'Beri akses', text: 'Kirim undangan agar karyawan bisa masuk ke aplikasi.' },
        { target: 'angka', title: 'Jumlah menurut status', text: 'Gambaran cepat keadaan karyawan saat ini.' },
        { target: 'cari', title: 'Cari dan saring', text: 'Menurut nomor, nama, email, status, atau departemen.' },
        { target: 'daftar', title: 'Daftar karyawan', text: 'Klik sebuah nama untuk membuka rinciannya.' },
    ],
    steps: [
        'Cari dengan nomor, nama, atau email, atau saring menurut status dan departemen (tulis departemen lengkap).',
        'Klik nama seorang karyawan untuk membuka rinciannya.',
        ...(props.can.create ? ['Tekan Tambah karyawan untuk memasukkan satu orang.'] : []),
        ...(allowed.value['employees.import']
            ? ['Tekan Impor untuk memasukkan banyak orang dari file Excel atau CSV.']
            : []),
        ...(props.can.invite ? ['Centang karyawan, lalu tekan Beri akses agar mereka diundang masuk.'] : []),
        ...(allowed.value['employees.export']
            ? ['Tekan Ekspor untuk mengunduh daftar sesuai saringan yang aktif.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Karyawan"
        description="Data karyawan organisasi ini. Cari, saring, lalu buka untuk melihat rinciannya."
    >
        <template #actions>
            <Dialog v-if="allowed['employees.export']">
                <DialogTrigger as-child>
                    <Button data-tour="ekspor" variant="outline">
                        <DownloadIcon aria-hidden="true" />
                        Ekspor
                    </Button>
                </DialogTrigger>
                <DialogContent class="max-h-[85vh] overflow-y-auto sm:max-w-xl">
                    <DialogHeader>
                        <DialogTitle>Ekspor karyawan</DialogTitle>
                        <DialogDescription>
                            {{ filtered ? 'Karyawan yang cocok dengan filter.' : 'Semua karyawan.' }} Pilih hanya kolom
                            yang diperlukan.
                        </DialogDescription>
                    </DialogHeader>
                    <ExportForm :filters="exportFilters()" :filtered="filtered" />
                </DialogContent>
            </Dialog>
            <Button data-tour="impor" v-if="allowed['employees.import']" as-child variant="outline">
                <Link :href="employeeRoutes.newImport">
                    <UploadIcon aria-hidden="true" />
                    Impor
                </Link>
            </Button>
            <ConfirmDialog
                v-if="can.invite"
                v-model:open="confirmingEveryone"
                title="Beri akses ke semua yang belum?"
                description="Undangan dikirim ke email setiap karyawan yang belum diberi akses atau yang sebelumnya gagal, paling banyak 500 orang sekali tekan."
                confirm-label="Kirim undangan"
                :processing="invitation.processing"
                @confirm="invite(true)"
            >
                <template #trigger>
                    <Button data-tour="undang" variant="outline">
                        <MailIcon aria-hidden="true" />
                        Beri akses ke semua yang belum
                    </Button>
                </template>
            </ConfirmDialog>
            <Button data-tour="tambah" v-if="can.create" as-child>
                <Link :href="employeeRoutes.create">
                    <PlusIcon aria-hidden="true" />
                    Tambah karyawan
                </Link>
            </Button>
        </template>
    </PageHeader>

    <div data-tour="angka"><EmployeeStats :counts="counts" /></div>

    <section aria-labelledby="daftar-karyawan" class="mt-6">
        <h2 id="daftar-karyawan" class="sr-only">Daftar karyawan</h2>

        <form data-tour="cari" role="search" @submit.prevent="apply">
            <Toolbar
                :filters="tabs"
                :filter="status"
                :query="q"
                placeholder="Cari nomor, nama, atau email"
                @update:filter="filterStatus"
                @update:query="search"
            >
                <template #extra>
                    <Input
                        class="w-full bg-background sm:w-48"
                        aria-label="Departemen, ditulis lengkap"
                        placeholder="Departemen"
                        autocomplete="off"
                        maxlength="120"
                        :model-value="department"
                        @update:model-value="filterDepartment"
                    />
                    <Button v-if="filtered" type="button" variant="ghost" @click="clearFilters">Hapus filter</Button>
                </template>
            </Toolbar>
        </form>

        <Notice
            v-if="unrevoked.length > 0"
            tone="warning"
            title="Akses karyawan yang sudah dihapus belum dicabut"
            class="mt-3"
        >
            <ul class="mb-2">
                <li v-for="left in unrevoked" :key="left.email">
                    {{ left.email }}<template v-if="left.message">: {{ left.message }}</template>
                </li>
            </ul>
            <Button v-if="can.invite" size="sm" variant="outline" :disabled="retry.processing" @click="revokeAgain">
                Cabut lagi
            </Button>
        </Notice>

        <Notice v-if="accessError" tone="danger" class="mt-3">{{ accessError }}</Notice>

        <div v-if="selected.length > 0" class="mt-3 flex flex-wrap items-center gap-3 rounded-lg border px-4 py-2.5">
            <p class="text-sm" role="status">{{ selected.length }} karyawan dipilih</p>
            <Button size="sm" :disabled="invitation.processing" @click="invite(false)">
                <MailIcon aria-hidden="true" />
                {{ invitation.processing ? 'Mengirim…' : 'Beri akses' }}
            </Button>
            <Button size="sm" variant="ghost" @click="selected = []">Batal pilih</Button>
        </div>

        <Card data-tour="daftar" class="mt-3 gap-0 py-0">
            <EmployeeTable
                v-if="employees.data.length > 0"
                v-model:selected="selected"
                :selectable="can.invite"
                :employees="employees.data"
                :statuses="statuses"
                :caption="filtered ? 'Karyawan yang cocok dengan filter' : 'Semua karyawan'"
            />

            <Empty v-else-if="!filtered && employees.total === 0" class="py-14">
                <EmptyHeader>
                    <EmptyMedia variant="icon">
                        <UsersIcon aria-hidden="true" />
                    </EmptyMedia>
                    <EmptyTitle>Belum ada karyawan</EmptyTitle>
                    <EmptyDescription>
                        Tambahkan karyawan satu per satu, atau impor banyak sekaligus dari file Excel atau CSV.
                    </EmptyDescription>
                </EmptyHeader>
                <EmptyContent
                    v-if="can.create || allowed['employees.import']"
                    class="flex-row flex-wrap justify-center"
                >
                    <Button v-if="allowed['employees.import']" as-child variant="outline">
                        <Link :href="employeeRoutes.newImport">Impor dari file</Link>
                    </Button>
                    <Button v-if="can.create" as-child>
                        <Link :href="employeeRoutes.create">Tambah karyawan</Link>
                    </Button>
                </EmptyContent>
            </Empty>

            <Empty v-else class="py-14">
                <EmptyHeader>
                    <EmptyMedia variant="icon">
                        <SearchIcon aria-hidden="true" />
                    </EmptyMedia>
                    <EmptyTitle>Tidak ada karyawan yang cocok</EmptyTitle>
                    <EmptyDescription>
                        Periksa ejaan pencarian. Departemen harus ditulis lengkap dan persis sama.
                    </EmptyDescription>
                </EmptyHeader>
                <EmptyContent>
                    <Button variant="outline" @click="clearFilters">Tampilkan semua karyawan</Button>
                </EmptyContent>
            </Empty>
        </Card>

        <footer
            v-if="employees.data.length > 0"
            class="mt-4 flex flex-col gap-3 px-1 sm:flex-row sm:items-center sm:justify-between"
        >
            <p class="text-sm text-muted-foreground">
                Menampilkan {{ formatNumber(employees.from ?? 0) }}–{{ formatNumber(employees.to ?? 0) }} dari
                {{ formatNumber(employees.total) }} karyawan
            </p>
            <nav v-if="employees.last_page > 1" aria-label="Halaman daftar karyawan">
                <ul class="flex flex-wrap items-center gap-1">
                    <li v-for="(link, index) in employees.links" :key="index">
                        <Button
                            v-if="link.url"
                            as-child
                            size="sm"
                            :variant="link.active ? 'outline' : 'ghost'"
                            :class="{ 'min-w-8': !isEdge(index) }"
                        >
                            <Link
                                :href="relativeUrl(link.url)"
                                :aria-current="link.active ? 'page' : undefined"
                                :aria-label="isEdge(index) ? undefined : `Halaman ${link.label}`"
                            >
                                <ChevronLeftIcon v-if="index === 0" aria-hidden="true" />
                                {{ pageLabel(link, index) }}
                                <ChevronRightIcon v-if="index === last" aria-hidden="true" />
                            </Link>
                        </Button>
                        <Button v-else-if="isEdge(index)" size="sm" variant="ghost" disabled>
                            <ChevronLeftIcon v-if="index === 0" aria-hidden="true" />
                            {{ pageLabel(link, index) }}
                            <ChevronRightIcon v-if="index === last" aria-hidden="true" />
                        </Button>
                        <span v-else aria-hidden="true" class="px-1.5 text-sm text-muted-foreground">…</span>
                    </li>
                </ul>
            </nav>
        </footer>
    </section>
</template>
