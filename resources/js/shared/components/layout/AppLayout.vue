<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import {
    ActivityIcon,
    ArchiveIcon,
    ArrowLeftRightIcon,
    AwardIcon,
    BanknoteIcon,
    BellIcon,
    BookOpenIcon,
    BriefcaseBusinessIcon,
    CalculatorIcon,
    CalendarCogIcon,
    CalendarDaysIcon,
    CalendarOffIcon,
    CalendarSyncIcon,
    ChartColumnIcon,
    ClipboardCheckIcon,
    ClipboardListIcon,
    ClockIcon,
    ContactRoundIcon,
    EraserIcon,
    EyeIcon,
    FileChartColumnIcon,
    FileClockIcon,
    GraduationCapIcon,
    FileCheck2Icon,
    FilePenLineIcon,
    FileSpreadsheetIcon,
    FingerprintIcon,
    GaugeIcon,
    GiftIcon,
    GitBranchIcon,
    GitCompareArrowsIcon,
    GlobeIcon,
    GoalIcon,
    Grid3x3Icon,
    HandCoinsIcon,
    InboxIcon,
    KeyRoundIcon,
    LayoutDashboardIcon,
    LifeBuoyIcon,
    ListChecksIcon,
    ListTodoIcon,
    MapPinIcon,
    MegaphoneIcon,
    MessageSquareHeartIcon,
    MessagesSquareIcon,
    NetworkIcon,
    PackageIcon,
    PartyPopperIcon,
    PercentIcon,
    PlugZapIcon,
    ReceiptIcon,
    ReceiptTextIcon,
    ScaleIcon,
    ScanTextIcon,
    ScrollTextIcon,
    SendIcon,
    ShieldAlertIcon,
    ShieldCheckIcon,
    SlidersHorizontalIcon,
    StarIcon,
    TargetIcon,
    TriangleAlertIcon,
    UploadIcon,
    UserRoundPlusIcon,
    UsersIcon,
    UsersRoundIcon,
    WalletIcon,
    WebhookIcon,
} from '@lucide/vue';
import { computed, watch, type Component, type CSSProperties } from 'vue';

import NavUser from '@/shared/components/layout/NavUser.vue';
import { setTimeZone } from '@/shared/lib/format';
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
    /** Other address prefixes of pages reached from it. */
    also?: string[];
    /** Holding it, or any one of them, offers the item. */
    permission?: Permission | Permission[];
    /** Concerns the whole company, so someone limited to branches is not offered it. */
    companyWide?: boolean;
};

const sections: { label?: string; items: NavItem[] }[] = [
    {
        items: [
            {
                href: '/dashboard',
                label: 'Ringkasan',
                icon: LayoutDashboardIcon,
                section: '/dashboard',
                also: ['/analytics/metrics'],
            },
        ],
    },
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
                href: '/reimbursements',
                label: 'Reimbursement',
                icon: ReceiptIcon,
                section: '/reimbursements',
                permission: 'self.view',
            },
            {
                href: '/cash-advances',
                label: 'Kasbon',
                icon: HandCoinsIcon,
                section: '/cash-advances',
                permission: 'self.view',
            },
            {
                href: '/earned-wage',
                label: 'Tarik upah',
                icon: WalletIcon,
                section: '/earned-wage',
                permission: 'self.view',
            },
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
        label: 'Rekrutmen',
        items: [
            {
                href: '/ats/requisitions',
                label: 'Permintaan tenaga kerja',
                icon: BriefcaseBusinessIcon,
                section: '/ats/requisitions',
                also: ['/ats/pipelines'],
                permission: ['ats.request', 'ats.recruit', 'ats.manage'],
            },
            {
                href: '/ats/candidates',
                label: 'Kandidat',
                icon: ContactRoundIcon,
                section: '/ats/candidates',
                also: ['/ats/applications'],
                permission: ['ats.recruit'],
            },
            {
                href: '/ats/talent-pool',
                label: 'Talent pool',
                icon: StarIcon,
                section: '/ats/talent-pool',
                permission: 'ats.recruit',
            },
            {
                href: '/ats/my-interviews',
                label: 'Wawancara saya',
                icon: MessagesSquareIcon,
                section: '/ats/my-interviews',
                also: ['/ats/applications'],
                permission: 'ats.evaluate',
            },
            {
                href: '/ats/onboarding',
                label: 'Onboarding',
                icon: UserRoundPlusIcon,
                section: '/ats/onboarding',
                also: ['/ats/onboarding-templates'],
                permission: 'ats.manage',
            },
            {
                href: '/ats/reports',
                label: 'Laporan rekrutmen',
                icon: ChartColumnIcon,
                section: '/ats/reports',
                permission: ['ats.recruit', 'ats.manage'],
            },
            {
                href: '/ats/retention-settings',
                label: 'Retensi data kandidat',
                icon: EraserIcon,
                section: '/ats/retention-settings',
                permission: 'ats.manage',
            },
            {
                href: '/ats/onboarding-tasks',
                label: 'Tugas onboarding',
                icon: ListTodoIcon,
                section: '/ats/onboarding-tasks',
                permission: ['onboarding.work', 'ats.manage', 'self.view'],
            },
        ],
    },
    {
        label: 'Kinerja',
        items: [
            {
                href: '/performance/my-goals',
                label: 'Target saya',
                icon: TargetIcon,
                section: '/performance/my-goals',
                permission: 'self.view',
            },
            {
                href: '/performance/team-goals',
                label: 'Target tim',
                icon: GoalIcon,
                section: '/performance/team-goals',
                permission: 'self.view',
            },
            {
                href: '/performance/my-reviews',
                label: 'Penilaian saya',
                icon: FilePenLineIcon,
                section: '/performance/my-reviews',
                permission: 'self.view',
            },
            {
                href: '/performance/peer-proposals',
                label: 'Rekan penilai',
                icon: UsersRoundIcon,
                section: '/performance/peer-proposals',
                permission: 'self.view',
            },
            {
                href: '/performance/one-on-ones',
                label: '1-on-1',
                icon: MessagesSquareIcon,
                section: '/performance/one-on-ones',
                permission: 'self.view',
            },
            {
                href: '/performance/feedback',
                label: 'Umpan balik',
                icon: MessageSquareHeartIcon,
                section: '/performance/feedback',
                permission: 'self.view',
            },
            {
                href: '/performance/kudos',
                label: 'Dinding kudos',
                icon: PartyPopperIcon,
                section: '/performance/kudos',
                permission: 'self.view',
            },
            {
                href: '/performance/my-result',
                label: 'Hasil saya',
                icon: ClipboardCheckIcon,
                section: '/performance/my-result',
                permission: 'self.view',
            },
            {
                href: '/performance/calibration',
                label: 'Kalibrasi',
                icon: ScaleIcon,
                section: '/performance/calibration',
                permission: 'self.view',
            },
            {
                href: '/performance/nine-box',
                label: '9-box',
                icon: Grid3x3Icon,
                section: '/performance/nine-box',
                permission: 'self.view',
            },
            {
                href: '/performance/reports',
                label: 'Laporan kinerja',
                icon: ChartColumnIcon,
                section: '/performance/reports',
                permission: 'self.view',
            },
            {
                href: '/performance/cycles',
                label: 'Siklus kinerja',
                icon: CalendarSyncIcon,
                section: '/performance/cycles',
                permission: 'performance.manage',
                companyWide: true,
            },
            {
                href: '/performance/competencies',
                label: 'Kompetensi',
                icon: AwardIcon,
                section: '/performance/competencies',
                permission: 'performance.manage',
                companyWide: true,
            },
        ],
    },
    {
        label: 'Pembelajaran',
        items: [
            {
                href: '/lms/my-learning',
                label: 'Pembelajaran saya',
                icon: BookOpenIcon,
                section: '/lms/my-learning',
                also: ['/lms/learning'],
                permission: 'self.view',
            },
            {
                href: '/lms/certificates',
                label: 'Sertifikat',
                icon: AwardIcon,
                section: '/lms/certificates',
                permission: 'self.view',
            },
            {
                href: '/lms/reports',
                label: 'Laporan belajar',
                icon: ChartColumnIcon,
                section: '/lms/reports',
                permission: 'self.view',
            },
            {
                href: '/lms/courses',
                label: 'Kursus',
                icon: GraduationCapIcon,
                section: '/lms/courses',
                permission: 'lms.manage',
                companyWide: true,
            },
            {
                href: '/lms/question-bank',
                label: 'Bank soal',
                icon: ListChecksIcon,
                section: '/lms/question-bank',
                permission: 'lms.manage',
                companyWide: true,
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
            {
                href: '/payroll/reports',
                label: 'Laporan payroll',
                icon: ChartColumnIcon,
                section: '/payroll/reports',
                permission: 'payroll.manage',
            },
            {
                href: '/payroll/reconciliation',
                label: 'Selisih akuntansi',
                icon: ScaleIcon,
                section: '/payroll/reconciliation',
                permission: 'payroll.manage',
            },
            {
                href: '/statutory/rates',
                label: 'Tarif dan iuran',
                icon: PercentIcon,
                section: '/statutory/rates',
                permission: 'statutory.manage',
                companyWide: true,
            },
            {
                href: '/statutory/employees',
                label: 'Pajak karyawan',
                icon: CalculatorIcon,
                section: '/statutory/employees',
                permission: 'statutory.manage',
                companyWide: true,
            },
            {
                href: '/statutory/holidays',
                label: 'Hari raya THR',
                icon: GiftIcon,
                section: '/statutory/holidays',
                permission: 'statutory.manage',
                companyWide: true,
            },
            {
                href: '/payroll/withholding',
                label: 'Data bukti potong',
                icon: FileSpreadsheetIcon,
                section: '/payroll/withholding',
                permission: 'statutory.manage',
                companyWide: true,
            },
            {
                href: '/earned-wage/exceptions',
                label: 'Antrean penarikan upah',
                icon: TriangleAlertIcon,
                section: '/earned-wage/exceptions',
                permission: 'earned_wage.manage',
                companyWide: true,
            },
            {
                href: '/earned-wage/exposure',
                label: 'Eksposur penarikan upah',
                icon: GaugeIcon,
                section: '/earned-wage/exposure',
                permission: 'earned_wage.manage',
                companyWide: true,
            },
            {
                href: '/earned-wage/settings',
                label: 'Aturan penarikan upah',
                icon: SlidersHorizontalIcon,
                section: '/earned-wage/settings',
                permission: 'earned_wage.manage',
                companyWide: true,
            },
            {
                href: '/payslips',
                label: 'Slip gaji',
                icon: ReceiptTextIcon,
                section: '/payslips',
                permission: 'self.view',
            },
        ],
    },
    {
        label: 'Analitik',
        items: [
            {
                href: '/analytics/reports',
                label: 'Laporan khusus',
                icon: FileChartColumnIcon,
                section: '/analytics/reports',
                also: ['/analytics/runs'],
                permission: 'analytics.view',
            },
            {
                href: '/analytics/approvals',
                label: 'Persetujuan ekspor',
                icon: ShieldCheckIcon,
                section: '/analytics/approvals',
                permission: ['employees.sensitive', 'audit.manage'],
            },
            {
                href: '/analytics/catalog',
                label: 'Katalog metrik',
                icon: ListChecksIcon,
                section: '/analytics/catalog',
                permission: 'analytics.view',
            },
            {
                href: '/analytics/settings',
                label: 'Pemantauan akses',
                icon: SlidersHorizontalIcon,
                section: '/analytics/settings',
                permission: 'analytics.manage',
                companyWide: true,
            },
        ],
    },
    {
        label: 'Kepatuhan',
        items: [
            {
                href: '/audit/trail',
                label: 'Jejak audit',
                icon: ScrollTextIcon,
                section: '/audit/trail',
                permission: 'audit.view',
                companyWide: true,
            },
            {
                href: '/audit/exports',
                label: 'Log ekspor',
                icon: FileClockIcon,
                section: '/audit/exports',
                permission: 'audit.view',
                companyWide: true,
            },
            {
                href: '/audit/anomalies',
                label: 'Anomali akses',
                icon: ShieldAlertIcon,
                section: '/audit/anomalies',
                permission: 'audit.view',
                companyWide: true,
            },
            {
                href: '/audit/privileges',
                label: 'Hak akses',
                icon: KeyRoundIcon,
                section: '/audit/privileges',
                permission: 'audit.view',
                companyWide: true,
            },
            {
                href: '/audit/retention',
                label: 'Retensi',
                icon: ArchiveIcon,
                section: '/audit/retention',
                permission: 'audit.view',
                companyWide: true,
            },
        ],
    },
    {
        label: 'Integrasi',
        items: [
            {
                href: '/integrations/subscriptions',
                label: 'Langganan webhook',
                icon: WebhookIcon,
                section: '/integrations/subscriptions',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/integrations/dead-letters',
                label: 'Antrean gagal',
                icon: InboxIcon,
                section: '/integrations/dead-letters',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/integrations/reconciliation',
                label: 'Rekonsiliasi event',
                icon: ScaleIcon,
                section: '/integrations/reconciliation',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/integrations/health',
                label: 'Kesehatan integrasi',
                icon: ActivityIcon,
                section: '/integrations/health',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/integrations/incidents',
                label: 'Insiden dukungan',
                icon: LifeBuoyIcon,
                section: '/integrations/incidents',
                permission: 'integrations.manage',
                companyWide: true,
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
                href: '/integrations/accounting',
                label: 'Titik akuntansi',
                icon: PlugZapIcon,
                section: '/integrations/accounting',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/integrations/deliveries',
                label: 'Antrean kiriman',
                icon: SendIcon,
                section: '/integrations/deliveries',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/integrations/receipts',
                label: 'Pembaca struk',
                icon: ScanTextIcon,
                section: '/integrations/receipts',
                permission: 'integrations.manage',
                companyWide: true,
            },
            {
                href: '/organization/time-zone',
                label: 'Zona waktu',
                icon: GlobeIcon,
                section: '/organization/time-zone',
                permission: 'permissions.manage',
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
// Before the page below renders, so that every time it shows is read by the company's clock.
watch(() => auth.value?.time_zone?.name, setTimeZone, { immediate: true, flush: 'sync' });
const { can } = useWorkspace();
const offered = (item: NavItem) =>
    (!item.permission || [item.permission].flat().some((one) => can(one))) &&
    !(item.companyWide && auth.value.restricted);
const visible = computed(() =>
    sections
        .map((group) => ({ ...group, items: group.items.filter(offered) }))
        .filter((group) => group.items.length > 0),
);

function isUnder(section: string): boolean {
    const path = page.url.split(/[?#]/)[0] ?? '';

    return path === section || path.startsWith(`${section}/`);
}

/**
 * The item with the most particular prefix the address is under: `/organization/chart` is not also
 * `/organization`. Of two with the same one, the one the person is offered.
 */
const here = computed(
    () =>
        sections
            .flatMap((group) => group.items)
            .flatMap((item) => [item.section, ...(item.also ?? [])].map((prefix) => ({ item, prefix })))
            .filter(({ prefix }) => isUnder(prefix))
            .sort((one, two) => two.prefix.length - one.prefix.length || +offered(two.item) - +offered(one.item))[0]
            ?.item,
);
const section = computed(() => here.value?.section);

/** What the breadcrumb calls the page; the profile and the bell are not in the list. */
const current = computed(() => {
    if (isUnder('/profile')) {
        return 'Profil saya';
    }

    return isUnder('/notifications') ? 'Notifikasi' : here.value?.label;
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
