<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import {
    BanknoteIcon,
    BellIcon,
    CalendarCogIcon,
    CalendarOffIcon,
    ChartColumnIcon,
    CalendarDaysIcon,
    ClockIcon,
    ClipboardCheckIcon,
    ClipboardListIcon,
    FileCheck2Icon,
    EyeIcon,
    FilePenLineIcon,
    FingerprintIcon,
    GitBranchIcon,
    GitCompareArrowsIcon,
    InboxIcon,
    LayoutDashboardIcon,
    MapPinIcon,
    MegaphoneIcon,
    NetworkIcon,
    PackageIcon,
    ShieldCheckIcon,
    UploadIcon,
    UsersIcon,
    UsersRoundIcon,
    ArrowLeftRightIcon,
} from '@lucide/vue';
import { computed, type Component, type CSSProperties } from 'vue';

import NavUser from '@/shared/components/layout/NavUser.vue';
import { Button } from '@/shared/components/ui/button';
import SidebarAutoClose from '@/shared/components/layout/SidebarAutoClose.vue';
import TenantSwitcher from '@/shared/components/layout/TenantSwitcher.vue';
import ThemeToggle from '@/shared/components/layout/ThemeToggle.vue';
import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from '@/shared/components/ui/breadcrumb';
import { Separator } from '@/shared/components/ui/separator';
import {
    Sidebar,
    SidebarContent,
    SidebarFooter,
    SidebarGroup,
    SidebarGroupContent,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarInset,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarProvider,
    SidebarRail,
    SidebarTrigger,
} from '@/shared/components/ui/sidebar';
import type { Permission } from '@/shared/types';
import { useWorkspace } from '@/shared/composables/useWorkspace';

type NavItem = {
    href: string;
    label: string;
    icon: Component;
    /** The address prefix that marks the item as the current page. */
    section: string;
    permission?: Permission;
    /** Concerns the whole company, so someone limited to branches is not offered it. */
    companyWide?: boolean;
};

const sections: { label?: string; items: NavItem[] }[] = [
    { items: [{ href: '/dashboard', label: 'Ringkasan', icon: LayoutDashboardIcon, section: '/dashboard' }] },
    {
        label: 'Kepegawaian',
        items: [
            {
                href: '/employees',
                label: 'Karyawan',
                icon: UsersIcon,
                section: '/employees',
                permission: 'employees.view',
            },
            {
                href: '/employment-approvals',
                label: 'Persetujuan',
                icon: ClipboardCheckIcon,
                section: '/employment-approvals',
                permission: 'employees.update',
            },
            {
                href: '/profile-changes',
                label: 'Perubahan data',
                icon: FileCheck2Icon,
                section: '/profile-changes',
                permission: 'employees.sensitive',
                companyWide: true,
            },
            {
                href: '/company-assets',
                label: 'Aset',
                icon: PackageIcon,
                section: '/company-assets',
                permission: 'employees.view',
            },
            {
                href: '/employee-reports',
                label: 'Laporan',
                icon: ClipboardListIcon,
                section: '/employee-reports',
                permission: 'employees.view',
            },
            {
                href: '/employee-reconciliations',
                label: 'Rekonsiliasi',
                icon: GitCompareArrowsIcon,
                section: '/employee-reconciliations',
                permission: 'employees.view',
                companyWide: true,
            },
            {
                href: '/employee-imports/create',
                label: 'Impor',
                icon: UploadIcon,
                section: '/employee-imports',
                permission: 'employees.import',
            },
        ],
    },
    {
        label: 'Organisasi',
        items: [
            {
                href: '/organization',
                label: 'Struktur',
                icon: NetworkIcon,
                section: '/organization',
                permission: 'employees.view',
            },
            {
                href: '/organization/chart',
                label: 'Bagan atasan',
                icon: GitBranchIcon,
                section: '/organization/chart',
                permission: 'employees.view',
            },
            {
                href: '/organization/reports',
                label: 'Laporan organisasi',
                icon: ChartColumnIcon,
                section: '/organization/reports',
                permission: 'employees.view',
            },
            { href: '/team', label: 'Tim saya', icon: UsersRoundIcon, section: '/team', permission: 'self.view' },
            {
                href: '/announcements',
                label: 'Pengumuman',
                icon: MegaphoneIcon,
                section: '/announcements',
                permission: 'self.view',
            },
        ],
    },
    {
        label: 'Kehadiran',
        items: [
            {
                href: '/attendance',
                label: 'Absensi saya',
                icon: FingerprintIcon,
                section: '/attendance',
                permission: 'self.view',
            },
            {
                href: '/attendance/swaps',
                label: 'Tukar shift',
                icon: ArrowLeftRightIcon,
                section: '/attendance/swaps',
                permission: 'self.view',
            },
            {
                href: '/attendance/approvals',
                label: 'Persetujuan absensi',
                icon: ClipboardCheckIcon,
                section: '/attendance/approvals',
                permission: 'self.view',
            },
            {
                href: '/attendance/reports',
                label: 'Laporan absensi',
                icon: ChartColumnIcon,
                section: '/attendance/reports',
                permission: 'self.view',
            },
            {
                href: '/attendance/roster',
                label: 'Roster',
                icon: CalendarDaysIcon,
                section: '/attendance/roster',
                permission: 'self.view',
            },
            {
                href: '/attendance/setup',
                label: 'Pengaturan absensi',
                icon: MapPinIcon,
                section: '/attendance/setup',
                permission: 'attendance.manage',
                companyWide: true,
            },
        ],
    },
    {
        label: 'Cuti & lembur',
        items: [
            { href: '/time-off', label: 'Cuti', icon: CalendarOffIcon, section: '/time-off', permission: 'self.view' },
            { href: '/overtime', label: 'Lembur', icon: ClockIcon, section: '/overtime', permission: 'self.view' },
            {
                href: '/approvals',
                label: 'Kotak persetujuan',
                icon: InboxIcon,
                section: '/approvals',
                permission: 'self.view',
            },
            {
                href: '/approval-reports',
                label: 'Laporan persetujuan',
                icon: ChartColumnIcon,
                section: '/approval-reports',
                permission: 'leave.manage',
                companyWide: true,
            },
            {
                href: '/time-off/admin',
                label: 'Kelola cuti',
                icon: CalendarCogIcon,
                section: '/time-off/admin',
                permission: 'leave.manage',
            },
        ],
    },
    {
        label: 'Penggajian',
        items: [
            {
                href: '/payroll',
                label: 'Simulasi payroll',
                icon: BanknoteIcon,
                section: '/payroll',
                permission: 'payroll.manage',
            },
        ],
    },
    {
        label: 'Administrasi',
        items: [
            {
                href: '/document-templates',
                label: 'Templat dokumen',
                icon: FilePenLineIcon,
                section: '/document-templates',
                permission: 'employees.sensitive',
                companyWide: true,
            },
            {
                href: '/employee-access-logs',
                label: 'Akses data rahasia',
                icon: EyeIcon,
                section: '/employee-access-logs',
                permission: 'employees.sensitive',
                companyWide: true,
            },
            {
                href: '/people',
                label: 'Izin',
                icon: ShieldCheckIcon,
                section: '/people',
                permission: 'permissions.manage',
            },
        ],
    },
];

const page = usePage();
const auth = computed(() => page.props.auth);
const { can } = useWorkspace();
const visible = computed(() =>
    sections
        .map((group) => ({
            ...group,
            items: group.items.filter(
                (item) => (!item.permission || can(item.permission)) && !(item.companyWide && auth.value.restricted),
            ),
        }))
        .filter((group) => group.items.length > 0),
);

function isUnder(section: string): boolean {
    const path = page.url.split(/[?#]/)[0] ?? '';

    return path === section || path.startsWith(`${section}/`);
}

/** The most particular section the address is under: `/organization/chart` is not also `/organization`. */
const section = computed(
    () =>
        sections
            .flatMap((group) => group.items)
            .map((item) => item.section)
            .filter(isUnder)
            .sort((one, other) => other.length - one.length)[0],
);

/** What the breadcrumb calls the page; the profile and the bell are not in the list. */
const current = computed(() => {
    if (isUnder('/profile')) {
        return 'Profil saya';
    }

    return isUnder('/notifications')
        ? 'Notifikasi'
        : sections.flatMap((group) => group.items).find((item) => item.section === section.value)?.label;
});

const toast = computed(() => (typeof page.flash.toast === 'string' ? page.flash.toast : ''));

// The proportions of the platform's console.
const proportions = {
    '--sidebar-width': 'calc(var(--spacing) * 72)',
    '--header-height': 'calc(var(--spacing) * 12)',
} as CSSProperties;
</script>

<template>
    <SidebarProvider :style="proportions">
        <SidebarAutoClose />
        <a
            href="#konten"
            class="sr-only rounded-md bg-background px-3 py-2 text-sm font-medium shadow focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50"
        >
            Lewati ke konten
        </a>

        <Sidebar variant="inset" collapsible="icon">
            <SidebarHeader>
                <TenantSwitcher />
            </SidebarHeader>

            <SidebarContent data-tour="menu">
                <nav aria-label="Navigasi utama">
                    <SidebarGroup v-for="(group, index) in visible" :key="group.label ?? index">
                        <SidebarGroupLabel v-if="group.label">{{ group.label }}</SidebarGroupLabel>
                        <SidebarGroupContent>
                            <SidebarMenu>
                                <SidebarMenuItem v-for="item in group.items" :key="item.href">
                                    <SidebarMenuButton
                                        as-child
                                        :is-active="item.section === section"
                                        :tooltip="item.label"
                                    >
                                        <Link
                                            :href="item.href"
                                            :aria-current="item.section === section ? 'page' : undefined"
                                        >
                                            <component :is="item.icon" aria-hidden="true" />
                                            <span>{{ item.label }}</span>
                                        </Link>
                                    </SidebarMenuButton>
                                </SidebarMenuItem>
                            </SidebarMenu>
                        </SidebarGroupContent>
                    </SidebarGroup>
                </nav>
            </SidebarContent>

            <SidebarFooter>
                <NavUser />
            </SidebarFooter>
            <SidebarRail />
        </Sidebar>

        <SidebarInset class="min-w-0">
            <header
                class="sticky top-0 z-10 flex h-(--header-height) shrink-0 items-center gap-2 border-b bg-background/90 px-4 backdrop-blur md:rounded-t-xl lg:px-6"
            >
                <SidebarTrigger class="-ml-1" />
                <Separator orientation="vertical" class="mx-2 h-4! self-center!" />
                <Breadcrumb aria-label="Jejak halaman" class="min-w-0">
                    <BreadcrumbList class="flex-nowrap">
                        <BreadcrumbItem class="hidden min-w-0 sm:block">
                            <BreadcrumbLink as-child>
                                <Link href="/dashboard" class="block max-w-60 truncate">{{ auth.tenant?.name }}</Link>
                            </BreadcrumbLink>
                        </BreadcrumbItem>
                        <template v-if="current">
                            <BreadcrumbSeparator class="hidden sm:block" />
                            <BreadcrumbItem>
                                <BreadcrumbPage>{{ current }}</BreadcrumbPage>
                            </BreadcrumbItem>
                        </template>
                    </BreadcrumbList>
                </Breadcrumb>
                <Button v-if="auth.tenant" as-child variant="ghost" size="icon" class="relative ml-auto">
                    <Link
                        href="/notifications"
                        :aria-label="auth.unread ? `Notifikasi, ${auth.unread} belum dibaca` : 'Notifikasi'"
                    >
                        <BellIcon aria-hidden="true" />
                        <span
                            v-if="auth.unread"
                            aria-hidden="true"
                            class="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[0.65rem] font-medium text-primary-foreground"
                        >
                            {{ auth.unread > 9 ? '9+' : auth.unread }}
                        </span>
                    </Link>
                </Button>
                <ThemeToggle :class="{ 'ml-auto': !auth.tenant }" />
            </header>

            <div id="konten" tabindex="-1" class="@container/main w-full flex-1 px-4 py-4 outline-none md:py-6 lg:px-6">
                <!-- Mounted all along, so a screen reader hears the message a write leaves. -->
                <p role="status" class="sr-only">{{ toast }}</p>
                <slot />
            </div>
        </SidebarInset>
    </SidebarProvider>
</template>
