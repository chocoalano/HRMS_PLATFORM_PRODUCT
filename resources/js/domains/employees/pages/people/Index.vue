<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { ChevronLeftIcon, ChevronRightIcon } from '@lucide/vue';
import { computed } from 'vue';

import { formatNumber } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import PersonAvatar from '@/shared/components/layout/PersonAvatar.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card } from '@/shared/components/ui/card';
import {
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from '@/shared/components/ui/table';
import { permissionLabels, roleLabels } from '@/shared/lib/labels';
import { relativeUrl } from '@/shared/lib/utils';
import type { Paginator, Permission, Role } from '@/shared/types';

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

const summary = computed(() => {
    const { from, to, total } = props.people;

    return `Menampilkan ${formatNumber(from ?? 0)}–${formatNumber(to ?? 0)} dari ${formatNumber(total)} orang`;
});

const guide = {
    id: 'izin',
    tour: [
        {
            target: 'daftar',
            title: 'Orang di organisasi ini',
            text: 'Tekan Atur akses pada seseorang untuk memberi atau mencabut peran dan izin.',
        },
    ],
    steps: [
        'Daftar ini berisi orang yang pernah masuk ke organisasi ini.',
        'Tekan Atur akses pada seseorang untuk memberi atau mencabut peran dan izin.',
        'Akses Anda sendiri hanya bisa diubah oleh admin platform atau orang lain yang mengatur izin.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Izin"
        :description="`Peran dan izin setiap orang yang pernah masuk ke ${tenantName}. Peran memberi sekumpulan izin sekaligus.`"
    />

    <section aria-labelledby="daftar-orang">
        <h2 id="daftar-orang" class="sr-only">Daftar orang</h2>

        <Card data-tour="daftar" class="gap-0 py-0">
            <!-- On a phone each row stacks, so the button stays on screen. -->
            <Table v-if="people.data.length > 0" class="max-sm:block">
                <TableCaption class="sr-only">Orang di {{ tenantName }} beserta peran dan izinnya</TableCaption>
                <TableHeader class="bg-muted max-sm:hidden">
                    <TableRow class="hover:bg-transparent">
                        <TableHead scope="col" class="pl-5">Nama</TableHead>
                        <TableHead scope="col">Data karyawan</TableHead>
                        <TableHead scope="col">Peran</TableHead>
                        <TableHead scope="col">Izin langsung</TableHead>
                        <TableHead scope="col" class="pr-5"><span class="sr-only">Tindakan</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody class="max-sm:block">
                    <TableRow
                        v-for="person in people.data"
                        :key="person.id"
                        class="max-sm:flex max-sm:flex-col max-sm:py-2"
                    >
                        <TableCell class="py-3 pl-5 whitespace-normal max-sm:pb-1 max-sm:pl-4">
                            <div class="flex items-center gap-3">
                                <PersonAvatar :name="person.name" />
                                <div class="min-w-0">
                                    <p class="font-medium wrap-break-word">
                                        {{ person.name }}
                                        <Badge v-if="person.is_self" variant="secondary" class="ml-2">Anda</Badge>
                                    </p>
                                    <p class="max-w-72 truncate text-muted-foreground">{{ person.email }}</p>
                                </div>
                            </div>
                        </TableCell>
                        <TableCell class="whitespace-normal max-sm:py-1 max-sm:pl-16">
                            <template v-if="person.employee">
                                <p>{{ person.employee.full_name }}</p>
                                <p class="text-muted-foreground tabular-nums">{{ person.employee.employee_number }}</p>
                            </template>
                            <span v-else class="text-muted-foreground">Belum tertaut</span>
                        </TableCell>
                        <TableCell class="whitespace-normal max-sm:py-1 max-sm:pl-16">
                            <ul v-if="person.roles.length > 0" class="flex flex-wrap gap-1" aria-label="Peran">
                                <li v-for="name in person.roles" :key="name">
                                    <Badge variant="secondary">{{ roleLabel(name) }}</Badge>
                                </li>
                            </ul>
                            <span v-else class="text-muted-foreground">Tanpa peran</span>
                        </TableCell>
                        <TableCell class="whitespace-normal max-sm:py-1 max-sm:pl-16">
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
                        <TableCell class="pr-5 text-right max-sm:pl-16 max-sm:text-left">
                            <Button v-if="canEdit(person)" as-child variant="outline" size="sm">
                                <Link
                                    :href="employeeRoutes.editPerson(person.id)"
                                    :aria-label="`Atur akses ${person.name}`"
                                >
                                    Atur akses
                                </Link>
                            </Button>
                            <span v-else class="text-sm text-muted-foreground">Akses Anda diatur orang lain</span>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>

            <p v-else class="px-6 py-14 text-center text-muted-foreground">
                Belum ada orang yang masuk ke {{ tenantName }}.
            </p>
        </Card>

        <footer
            v-if="people.data.length > 0"
            class="mt-4 flex flex-col gap-3 px-1 sm:flex-row sm:items-center sm:justify-between"
        >
            <p class="text-sm text-muted-foreground">{{ summary }}</p>
            <nav v-if="people.last_page > 1" aria-label="Halaman daftar orang" class="flex items-center gap-1">
                <Button v-if="people.prev_page_url" as-child size="sm" variant="ghost">
                    <Link :href="relativeUrl(people.prev_page_url)">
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
                    <Link :href="relativeUrl(people.next_page_url)">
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
