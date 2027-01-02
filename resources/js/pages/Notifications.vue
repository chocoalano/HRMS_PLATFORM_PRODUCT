<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { BellIcon, CheckIcon, ChevronLeftIcon, ChevronRightIcon } from '@lucide/vue';
import { computed } from 'vue';

import EmailSettings, { type CompanyEmail } from '@/shared/components/feedback/EmailSettings.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDateTime } from '@/shared/lib/format';
import { relativeUrl } from '@/shared/lib/utils';

type Notice = {
    id: number;
    title: string;
    link: string | null;
    read: boolean;
    important: boolean;
    created_at: string;
};

const props = defineProps<{
    tenant: string;
    notifications: { data: Notice[]; prev_page_url: string | null; next_page_url: string | null };
    email: boolean;
    company: CompanyEmail | null;
}>();

const waiting = computed(() => props.notifications.data.some((notice) => !notice.read));

function read(notice: Notice) {
    router.put(`/notifications/${notice.id}`, { tenant: props.tenant }, { preserveScroll: true });
}

function readAll() {
    router.post('/notification-reads', { tenant: props.tenant }, { preserveScroll: true });
}

const guide = computed(() => ({
    id: 'notifikasi',
    tour: [
        { target: 'kosong', title: 'Belum ada notifikasi', text: 'Pengingat muncul di sini menjelang harinya.' },
        {
            target: 'daftar',
            title: 'Daftar notifikasi',
            text: 'Tekan Buka untuk melihat datanya, lalu tandai dibaca setelah ditindaklanjuti.',
        },
        { target: 'baca-semua', title: 'Tandai semua dibaca', text: 'Mengosongkan angka di lonceng sekaligus.' },
        { target: 'email', title: 'Email', text: 'Pilih apakah pemberitahuan juga dikirim ke email Anda.' },
        ...(props.company
            ? [
                  {
                      target: 'email-perusahaan',
                      title: 'Email perusahaan',
                      text: 'Pilih jenis yang diemailkan, tulis salam penutup, dan kirim ulang yang gagal.',
                  },
                  {
                      target: 'templat',
                      title: 'Prioritas dan templat',
                      text: 'Tandai jenis yang penting dan tulis judul serta pembuka emailnya.',
                  },
              ]
            : []),
    ],
    steps: [
        'Pengingat untuk Anda muncul di sini: kontrak, masa percobaan, dan dokumen yang akan berakhir, serta ulang tahun.',
        'Tekan Buka untuk melihat data yang bersangkutan.',
        'Tandai dibaca setelah ditindaklanjuti; angka di lonceng berkurang.',
        'Email hanya salinan. Matikan di bagian Email bila tidak perlu.',
        ...(props.company ? ['Jenis yang ditandai penting diberi label Penting bagi semua orang.'] : []),
    ],
}));
</script>

<template>
    <PageHeader :guide="guide" title="Notifikasi" description="Hal yang perlu Anda perhatikan, yang terbaru di atas.">
        <template v-if="waiting" #actions>
            <Button data-tour="baca-semua" variant="outline" @click="readAll">
                <CheckIcon aria-hidden="true" />
                Tandai semua dibaca
            </Button>
        </template>
    </PageHeader>

    <Empty data-tour="kosong" v-if="!notifications.data.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><BellIcon /></EmptyMedia>
            <EmptyTitle>Belum ada notifikasi</EmptyTitle>
            <EmptyDescription
                >Pengingat muncul di sini 30, 14, 7, dan 1 hari sebelum harinya; kontrak kerja juga 90 dan 60 hari
                sebelumnya.</EmptyDescription
            >
        </EmptyHeader>
    </Empty>

    <Card data-tour="daftar" v-else class="gap-0 py-0">
        <CardContent class="px-0">
            <ul class="divide-y">
                <li
                    v-for="notice in notifications.data"
                    :key="notice.id"
                    class="flex flex-col gap-2 px-4 py-3 sm:flex-row sm:items-center sm:justify-between"
                >
                    <div class="min-w-0">
                        <p class="text-sm break-words" :class="{ 'font-medium': !notice.read }">
                            <Badge v-if="!notice.read" class="mr-2">Baru</Badge>
                            <Badge v-if="notice.important" variant="destructive" class="mr-2">Penting</Badge
                            >{{ notice.title }}
                        </p>
                        <p class="text-xs text-muted-foreground">{{ formatDateTime(notice.created_at) }}</p>
                    </div>
                    <div class="flex shrink-0 gap-2">
                        <Button v-if="notice.link" as-child variant="outline" size="sm">
                            <Link :href="notice.link">Buka</Link>
                        </Button>
                        <Button v-if="!notice.read" variant="ghost" size="sm" @click="read(notice)">
                            Tandai dibaca
                        </Button>
                    </div>
                </li>
            </ul>
        </CardContent>
    </Card>

    <nav
        v-if="notifications.prev_page_url || notifications.next_page_url"
        class="mt-4 flex justify-end gap-1"
        aria-label="Halaman notifikasi"
    >
        <Button v-if="notifications.prev_page_url" as-child size="sm" variant="ghost">
            <Link :href="relativeUrl(notifications.prev_page_url)">
                <ChevronLeftIcon aria-hidden="true" />
                Sebelumnya
            </Link>
        </Button>
        <Button v-if="notifications.next_page_url" as-child size="sm" variant="ghost">
            <Link :href="relativeUrl(notifications.next_page_url)">
                Berikutnya
                <ChevronRightIcon aria-hidden="true" />
            </Link>
        </Button>
    </nav>

    <EmailSettings :tenant="tenant" :email="email" :company="company" />
</template>
