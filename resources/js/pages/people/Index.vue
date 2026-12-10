<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { ChevronLeftIcon, ChevronRightIcon } from '@lucide/vue';
import { computed } from 'vue';

import PageHeader from '@/components/PageHeader.vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { permissionLabels, roleLabels } from '@/lib/labels';
import type { Paginator, Permission, Role } from '@/types';

type Person = {
    id: number;
    name: string;
    email: string;
    roles: string[];
    /** The permissions granted to the person directly, apart from what their roles hold. */
    permissions: string[];
    /** The employee record linked to the person's account in this organisation. */
    employee: { employee_number: string; full_name: string } | null;
    /** Whether this is the person looking at the list. */
    is_self: boolean;
};

const props = defineProps<{
    tenant: string;
    people: Paginator<Person>;
    roles: Role[];
    permissions: Permission[];
}>();

const page = usePage();
const tenantName = computed(() => page.props.auth.tenant?.name ?? 'organisasi ini');

/** Only a platform administrator may change their own access; the server refuses anyone else. */
function canEdit(person: Person): boolean {
    return !person.is_self || page.props.auth.is_admin;
}

function isRole(name: string): name is Role {
    return Object.hasOwn(roleLabels, name);
}

/** A role made outside this app has no label here; its own name is shown. */
function roleLabel(name: string): string {
    return isRole(name) ? roleLabels[name] : name;
}

function isPermission(name: string): name is Permission {
    return Object.hasOwn(permissionLabels, name);
}

function permissionLabel(name: string): string {
    return isPermission(name) ? permissionLabels[name] : name;
}

/** The paginator's links are absolute; visit them on whatever address the app was opened at. */
function relative(url: string): string {
    const parsed = new URL(url, window.location.href);

    return `${parsed.pathname}${parsed.search}`;
}

const numbers = new Intl.NumberFormat('id-ID');
const summary = computed(() => {
    const { from, to, total } = props.people;

    return `Menampilkan ${numbers.format(from ?? 0)}–${numbers.format(to ?? 0)} dari ${numbers.format(total)} orang`;
});
</script>

<template>
    <PageHeader
        title="Izin"
        :description="`Peran dan izin setiap orang yang pernah masuk ke ${tenantName}. Peran memberi sekumpulan izin sekaligus.`"
    />

    <section aria-labelledby="daftar-orang" class="overflow-hidden rounded-xl border bg-background">
        <h2 id="daftar-orang" class="sr-only">Daftar orang</h2>

        <Table v-if="people.data.length > 0">
            <TableCaption class="sr-only">Orang di {{ tenantName }} beserta peran dan izinnya</TableCaption>
            <TableHeader>
                <TableRow class="hover:bg-transparent">
                    <TableHead scope="col" class="pl-4">Nama</TableHead>
                    <TableHead scope="col">Data karyawan</TableHead>
                    <TableHead scope="col">Peran</TableHead>
                    <TableHead scope="col">Izin langsung</TableHead>
                    <TableHead scope="col" class="pr-4"><span class="sr-only">Tindakan</span></TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="person in people.data" :key="person.id">
                    <TableCell class="max-w-72 pl-4 whitespace-normal">
                        <p class="font-medium">{{ person.name }}</p>
                        <p class="truncate text-muted-foreground">{{ person.email }}</p>
                    </TableCell>
                    <TableCell class="whitespace-normal">
                        <template v-if="person.employee">
                            <p>{{ person.employee.full_name }}</p>
                            <p class="text-muted-foreground tabular-nums">{{ person.employee.employee_number }}</p>
                        </template>
                        <span v-else class="text-muted-foreground">Belum tertaut</span>
                    </TableCell>
                    <TableCell class="whitespace-normal">
                        <ul v-if="person.roles.length > 0" class="flex flex-wrap gap-1" aria-label="Peran">
                            <li v-for="name in person.roles" :key="name">
                                <Badge variant="secondary">{{ roleLabel(name) }}</Badge>
                            </li>
                        </ul>
                        <span v-else class="text-muted-foreground">Tanpa peran</span>
                    </TableCell>
                    <TableCell class="whitespace-normal">
                        <ul
                            v-if="person.permissions.length > 0"
                            class="flex flex-wrap gap-1"
                            aria-label="Izin langsung"
                        >
                            <li v-for="name in person.permissions" :key="name">
                                <Badge variant="outline">{{ permissionLabel(name) }}</Badge>
                            </li>
                        </ul>
                        <span v-else class="text-muted-foreground">Tidak ada</span>
                    </TableCell>
                    <TableCell class="pr-4 text-right">
                        <Button v-if="canEdit(person)" as-child variant="outline" size="sm">
                            <Link :href="`/people/${person.id}/edit`" :aria-label="`Atur akses ${person.name}`">
                                Atur akses
                            </Link>
                        </Button>
                        <span v-else class="text-sm text-muted-foreground">Akses Anda diatur orang lain</span>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>

        <p v-else class="px-6 py-14 text-center text-sm text-muted-foreground">
            Belum ada orang yang masuk ke {{ tenantName }}.
        </p>

        <footer
            v-if="people.data.length > 0"
            class="flex flex-col gap-3 border-t px-4 py-3 sm:flex-row sm:items-center sm:justify-between"
        >
            <p class="text-sm text-muted-foreground">{{ summary }}</p>
            <nav v-if="people.last_page > 1" aria-label="Halaman daftar orang" class="flex items-center gap-1">
                <Button v-if="people.prev_page_url" as-child size="sm" variant="ghost">
                    <Link :href="relative(people.prev_page_url)">
                        <ChevronLeftIcon aria-hidden="true" />
                        Sebelumnya
                    </Link>
                </Button>
                <Button v-else size="sm" variant="ghost" disabled>
                    <ChevronLeftIcon aria-hidden="true" />
                    Sebelumnya
                </Button>
                <span class="px-2 text-sm tabular-nums">
                    Halaman {{ people.current_page }} dari {{ people.last_page }}
                </span>
                <Button v-if="people.next_page_url" as-child size="sm" variant="ghost">
                    <Link :href="relative(people.next_page_url)">
                        Berikutnya
                        <ChevronRightIcon aria-hidden="true" />
                    </Link>
                </Button>
                <Button v-else size="sm" variant="ghost" disabled>
                    Berikutnya
                    <ChevronRightIcon aria-hidden="true" />
                </Button>
            </nav>
        </footer>
    </section>
</template>
