<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import {
    ChevronDownIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    DownloadIcon,
    PlusIcon,
    SearchIcon,
    UploadIcon,
    UsersIcon,
} from '@lucide/vue';
import { useDebounceFn } from '@vueuse/core';
import { computed, ref } from 'vue';

import EmployeeTable from '@/components/EmployeeTable.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import type { Choice, Employee, EmployeeStatus, Paginator, PaginatorLink } from '@/types';

type Filters = {
    q: string | null;
    status: EmployeeStatus | null;
    department: string | null;
    page: number | null;
};

const props = defineProps<{
    tenant: string;
    employees: Paginator<Employee>;
    filters: Filters;
    statuses: Choice<EmployeeStatus>[];
    can: { create: boolean; update: boolean; delete: boolean };
}>();

const page = usePage();
const allowed = computed(() => page.props.auth.can);

// The status list has no empty item, so "every status" needs a value of its own.
const EVERY_STATUS = 'all';

const q = ref(props.filters.q ?? '');
const status = ref<string>(props.filters.status ?? EVERY_STATUS);
const department = ref(props.filters.department ?? '');

const filtered = computed(() => Boolean(props.filters.q || props.filters.status || props.filters.department));

/** The query of the list as filtered now. Leaving `page` out starts again at the first page. */
function query(): Record<string, string> {
    const values: Record<string, string> = {
        q: q.value.trim(),
        status: status.value === EVERY_STATUS ? '' : status.value,
        department: department.value.trim(),
    };

    return Object.fromEntries(Object.entries(values).filter(([, value]) => value !== ''));
}

function apply() {
    router.get('/employees', query(), { preserveState: true, preserveScroll: true, replace: true });
}

const applyWhileTyping = useDebounceFn(apply, 350);

function search(value: string | number) {
    q.value = String(value);
    void applyWhileTyping();
}

function filterDepartment(value: string | number) {
    department.value = String(value);
    void applyWhileTyping();
}

function filterStatus(value: unknown) {
    if (typeof value !== 'string') {
        return;
    }
    status.value = value;
    apply();
}

function clearFilters() {
    q.value = '';
    status.value = EVERY_STATUS;
    department.value = '';
    apply();
}

/** A download, not a page: a plain link that carries the filters the list shows. */
function exportUrl(format: 'xlsx' | 'csv'): string {
    const params = new URLSearchParams({ format });
    for (const key of ['q', 'status', 'department'] as const) {
        const value = props.filters[key];
        if (value) {
            params.set(key, value);
        }
    }

    return `/employee-exports?${params.toString()}`;
}

/** The paginator's links are absolute; visit them on whatever address the app was opened at. */
function relative(url: string): string {
    const parsed = new URL(url, window.location.href);

    return `${parsed.pathname}${parsed.search}`;
}

const numbers = new Intl.NumberFormat('id-ID');
const lastLink = computed(() => props.employees.links.length - 1);

function pageLabel(link: PaginatorLink, index: number): string {
    if (index === 0) {
        return 'Sebelumnya';
    }
    if (index === lastLink.value) {
        return 'Berikutnya';
    }

    return link.label;
}
</script>

<template>
    <PageHeader
        title="Karyawan"
        description="Data karyawan organisasi ini. Cari, saring, lalu buka untuk melihat rinciannya."
    >
        <template #actions>
            <DropdownMenu v-if="allowed['employees.export']">
                <DropdownMenuTrigger as-child>
                    <Button variant="outline">
                        <DownloadIcon aria-hidden="true" />
                        Ekspor
                        <ChevronDownIcon aria-hidden="true" class="text-muted-foreground" />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" class="w-60">
                    <DropdownMenuLabel class="font-normal text-muted-foreground">
                        {{ filtered ? 'Karyawan yang cocok dengan filter' : 'Semua karyawan' }}
                    </DropdownMenuLabel>
                    <DropdownMenuItem as-child>
                        <a :href="exportUrl('xlsx')">Excel (.xlsx)</a>
                    </DropdownMenuItem>
                    <DropdownMenuItem as-child>
                        <a :href="exportUrl('csv')">CSV (.csv)</a>
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
            <Button v-if="allowed['employees.import']" as-child variant="outline">
                <Link href="/employee-imports/create">
                    <UploadIcon aria-hidden="true" />
                    Impor
                </Link>
            </Button>
            <Button v-if="can.create" as-child>
                <Link href="/employees/create">
                    <PlusIcon aria-hidden="true" />
                    Tambah karyawan
                </Link>
            </Button>
        </template>
    </PageHeader>

    <section aria-labelledby="daftar-karyawan" class="overflow-hidden rounded-xl border bg-background">
        <h2 id="daftar-karyawan" class="sr-only">Daftar karyawan</h2>

        <form
            role="search"
            class="grid gap-3 border-b p-4 sm:grid-cols-[minmax(0,1fr)_11rem_13rem_auto] sm:items-end"
            @submit.prevent="apply"
        >
            <div class="flex flex-col gap-2">
                <Label for="cari">Cari</Label>
                <div class="relative">
                    <SearchIcon
                        aria-hidden="true"
                        class="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                    />
                    <Input
                        id="cari"
                        type="search"
                        class="pl-8"
                        placeholder="Nomor, nama, atau email"
                        autocomplete="off"
                        maxlength="100"
                        :model-value="q"
                        @update:model-value="search"
                    />
                </div>
            </div>
            <div class="flex flex-col gap-2">
                <Label for="status">Status</Label>
                <Select :model-value="status" @update:model-value="filterStatus">
                    <SelectTrigger id="status" class="w-full">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem :value="EVERY_STATUS">Semua status</SelectItem>
                        <SelectItem v-for="choice in statuses" :key="choice.value" :value="choice.value">
                            {{ choice.label }}
                        </SelectItem>
                    </SelectContent>
                </Select>
            </div>
            <div class="flex flex-col gap-2">
                <Label for="departemen">Departemen</Label>
                <Input
                    id="departemen"
                    placeholder="Nama lengkap departemen"
                    autocomplete="off"
                    maxlength="120"
                    :model-value="department"
                    @update:model-value="filterDepartment"
                />
            </div>
            <Button v-if="filtered" type="button" variant="ghost" @click="clearFilters">Hapus filter</Button>
        </form>

        <EmployeeTable
            v-if="employees.data.length > 0"
            :employees="employees.data"
            :statuses="statuses"
            :caption="filtered ? 'Karyawan yang cocok dengan filter' : 'Semua karyawan'"
        />

        <div
            v-else-if="!filtered && employees.total === 0"
            class="flex flex-col items-center gap-3 px-6 py-14 text-center"
        >
            <UsersIcon aria-hidden="true" class="size-8 text-muted-foreground" />
            <div class="flex flex-col gap-1">
                <p class="font-medium">Belum ada karyawan</p>
                <p class="max-w-sm text-sm text-muted-foreground">
                    Tambahkan karyawan satu per satu, atau impor banyak sekaligus dari file Excel atau CSV.
                </p>
            </div>
            <div v-if="can.create || allowed['employees.import']" class="flex flex-wrap justify-center gap-2">
                <Button v-if="allowed['employees.import']" as-child variant="outline">
                    <Link href="/employee-imports/create">Impor dari file</Link>
                </Button>
                <Button v-if="can.create" as-child>
                    <Link href="/employees/create">Tambah karyawan</Link>
                </Button>
            </div>
        </div>

        <div v-else class="flex flex-col items-center gap-3 px-6 py-14 text-center">
            <SearchIcon aria-hidden="true" class="size-8 text-muted-foreground" />
            <div class="flex flex-col gap-1">
                <p class="font-medium">Tidak ada karyawan yang cocok</p>
                <p class="max-w-sm text-sm text-muted-foreground">
                    Periksa ejaan pencarian. Departemen harus ditulis lengkap dan persis sama.
                </p>
            </div>
            <Button variant="outline" @click="clearFilters">Tampilkan semua karyawan</Button>
        </div>

        <footer
            v-if="employees.data.length > 0"
            class="flex flex-col gap-3 border-t px-4 py-3 sm:flex-row sm:items-center sm:justify-between"
        >
            <p class="text-sm text-muted-foreground">
                Menampilkan {{ numbers.format(employees.from ?? 0) }}–{{ numbers.format(employees.to ?? 0) }} dari
                {{ numbers.format(employees.total) }} karyawan
            </p>
            <nav v-if="employees.last_page > 1" aria-label="Halaman daftar karyawan">
                <ul class="flex flex-wrap items-center gap-1">
                    <li v-for="(link, index) in employees.links" :key="index">
                        <Button
                            v-if="link.url"
                            as-child
                            size="sm"
                            :variant="link.active ? 'outline' : 'ghost'"
                            :class="{ 'min-w-8': index !== 0 && index !== lastLink }"
                        >
                            <Link
                                :href="relative(link.url)"
                                :aria-current="link.active ? 'page' : undefined"
                                :aria-label="index === 0 || index === lastLink ? undefined : `Halaman ${link.label}`"
                            >
                                <ChevronLeftIcon v-if="index === 0" aria-hidden="true" />
                                {{ pageLabel(link, index) }}
                                <ChevronRightIcon v-if="index === lastLink" aria-hidden="true" />
                            </Link>
                        </Button>
                        <Button v-else-if="index === 0 || index === lastLink" size="sm" variant="ghost" disabled>
                            <ChevronLeftIcon v-if="index === 0" aria-hidden="true" />
                            {{ pageLabel(link, index) }}
                            <ChevronRightIcon v-if="index === lastLink" aria-hidden="true" />
                        </Button>
                        <span v-else aria-hidden="true" class="px-1.5 text-sm text-muted-foreground">…</span>
                    </li>
                </ul>
            </nav>
        </footer>
    </section>
</template>
