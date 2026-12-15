<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { CheckIcon, DownloadIcon, MegaphoneIcon, PencilIcon, PlusIcon, SendIcon, Undo2Icon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDateTime } from '@/shared/lib/format';
import { organizationRoutes } from '../../api/routes';
import AnnouncementForm from '../../components/AnnouncementForm.vue';
import PollPanel from '../../components/PollPanel.vue';
import type { Branch, ManagedAnnouncement, MyAnnouncement } from '../../types';

const props = defineProps<{
    tenant: string;
    linked: boolean;
    mine: MyAnnouncement[];
    managed: ManagedAnnouncement[];
    departments: string[];
    branches: Branch[];
    can: { manage: boolean };
}>();

/** The one being written: an id, `new`, or none. */
const writing = ref<number | 'new' | null>(null);
const rewritten = computed(() => props.managed.find((one) => one.id === writing.value) ?? null);

const action = useForm({ tenant: props.tenant });
/** What is being confirmed, such as `publish:3`. */
const asking = ref<string | null>(null);
const confirmed = { preserveScroll: true, onSuccess: () => (asking.value = null) };
const publish = (id: number) => action.post(organizationRoutes.publication(id), confirmed);
const withdraw = (id: number) => action.delete(organizationRoutes.announcement(id), confirmed);
const markRead = (id: number) => action.put(organizationRoutes.announcementRead(id), { preserveScroll: true });

function audienceLabel(one: ManagedAnnouncement) {
    if (one.audience === 'department') {
        return `Departemen ${one.department}`;
    }
    if (one.audience === 'branch') {
        return `Cabang ${props.branches.find((branch) => branch.id === one.branch_id)?.name ?? 'tidak dikenal'}`;
    }

    return 'Seluruh perusahaan';
}

const statuses = { draft: 'Draf', scheduled: 'Terjadwal', published: 'Terbit', withdrawn: 'Ditarik' } as const;

const guide = computed(() => ({
    id: 'pengumuman',
    tour: [
        ...(props.can.manage
            ? [
                  {
                      target: 'kelola',
                      title: 'Tulis lalu terbitkan',
                      text: 'Simpan sebagai draf, atau jadwalkan. Bisa dilengkapi lampiran dan polling. Penerima baru melihatnya setelah terbit.',
                  },
              ]
            : []),
        {
            target: 'untuk-anda',
            title: 'Untuk Anda',
            text: 'Pengumuman yang ditujukan kepada Anda, yang terbaru di atas.',
        },
    ],
    steps: [
        'Setelah membaca, tekan tombol pada pengumumannya. Yang dicatat adalah versi dan waktunya.',
        'Bila ada polling, pilih satu jawaban. Hasilnya terlihat setelah Anda memilih, dan pilihan boleh diganti.',
        ...(props.can.manage
            ? [
                  'Mengubah pengumuman yang sudah terbit membuat versi baru, dan penerima diberi tahu lagi.',
                  'Menarik pengumuman menyembunyikannya dari semua penerima.',
                  'Pengumuman terjadwal terbit sendiri dalam satu menit dari waktunya.',
              ]
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Pengumuman"
        description="Kabar resmi dari perusahaan, dan siapa yang sudah membacanya."
    />

    <Card v-if="can.manage" data-tour="kelola" class="mb-6">
        <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-3">
            <div>
                <h2 class="text-base font-medium">Kelola pengumuman</h2>
                <CardDescription>Tulis, terbitkan, dan pantau yang sudah membaca.</CardDescription>
            </div>
            <Button v-if="writing === null" size="sm" @click="writing = 'new'">
                <PlusIcon aria-hidden="true" />
                Tulis pengumuman
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <AnnouncementForm
                v-if="writing !== null"
                :key="writing"
                :tenant="tenant"
                :one="rewritten"
                :departments="departments"
                :branches="branches"
                @done="writing = null"
            />

            <p v-if="!managed.length && writing === null" class="text-sm text-muted-foreground">
                Belum ada yang ditulis. Tekan Tulis pengumuman untuk membuat draf pertama.
            </p>

            <ul v-if="managed.length" class="divide-y">
                <li v-for="one in managed" :key="one.id" class="flex flex-col gap-2 py-4 first:pt-0">
                    <div class="flex flex-wrap items-center gap-2">
                        <Badge :variant="one.status === 'published' ? 'default' : 'secondary'">
                            {{ statuses[one.status] }}
                        </Badge>
                        <p class="font-medium break-words">{{ one.title }}</p>
                        <Badge v-if="one.version > 1" variant="outline">Versi {{ one.version }}</Badge>
                    </div>
                    <p class="text-sm text-muted-foreground">
                        {{ audienceLabel(one) }}
                        <template v-if="one.status === 'draft' || one.status === 'scheduled'">
                            · {{ one.audience_count }} orang akan menerima
                        </template>
                        <template v-else>
                            · Dibaca {{ one.readers.length }} dari {{ one.audience_count }} orang
                        </template>
                    </p>
                    <p v-if="one.status === 'scheduled' && one.publish_at" class="text-sm">
                        Terbit otomatis {{ formatDateTime(one.publish_at) }}
                    </p>
                    <Button v-if="one.attachment" as-child size="sm" variant="link" class="self-start px-0">
                        <a :href="organizationRoutes.announcementAttachment(one.id)">
                            <DownloadIcon aria-hidden="true" />
                            Unduh {{ one.attachment }}
                        </a>
                    </Button>
                    <PollPanel v-if="one.poll" :id="one.id" :tenant="tenant" :poll="one.poll" />
                    <p v-if="one.readers.length" class="text-sm break-words text-muted-foreground">
                        Sudah membaca: {{ one.readers.map((reader) => reader.name).join(', ') }}
                    </p>
                    <div v-if="one.status !== 'withdrawn'" class="flex flex-wrap gap-2">
                        <ConfirmDialog
                            v-if="one.status === 'draft' || one.status === 'scheduled'"
                            :open="asking === `publish:${one.id}`"
                            title="Terbitkan pengumuman ini?"
                            :description="`${one.audience_count} orang akan bisa membacanya dan menerima notifikasi.`"
                            confirm-label="Terbitkan"
                            :processing="action.processing"
                            @update:open="asking = $event ? `publish:${one.id}` : null"
                            @confirm="publish(one.id)"
                        >
                            <template #trigger>
                                <Button size="sm">
                                    <SendIcon aria-hidden="true" />
                                    Terbitkan
                                </Button>
                            </template>
                        </ConfirmDialog>
                        <Button size="sm" variant="outline" :aria-label="`Ubah ${one.title}`" @click="writing = one.id">
                            <PencilIcon aria-hidden="true" />
                            Ubah
                        </Button>
                        <ConfirmDialog
                            :open="asking === `withdraw:${one.id}`"
                            title="Tarik pengumuman ini?"
                            description="Penerima tidak bisa melihatnya lagi. Catatan siapa yang sudah membaca tetap disimpan."
                            confirm-label="Tarik pengumuman"
                            destructive
                            :processing="action.processing"
                            @update:open="asking = $event ? `withdraw:${one.id}` : null"
                            @confirm="withdraw(one.id)"
                        >
                            <template #trigger>
                                <Button size="sm" variant="ghost" :aria-label="`Tarik ${one.title}`">
                                    <Undo2Icon aria-hidden="true" />
                                    Tarik
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </div>
                </li>
            </ul>
        </CardContent>
    </Card>

    <section data-tour="untuk-anda" class="flex flex-col gap-4">
        <h2 class="text-base font-medium">Untuk Anda</h2>
        <Notice v-if="!linked" tone="warning">
            Akun Anda belum terhubung ke data karyawan, jadi belum ada pengumuman yang ditujukan kepada Anda.
        </Notice>
        <Empty v-if="!mine.length" class="border">
            <EmptyHeader>
                <EmptyMedia variant="icon"><MegaphoneIcon /></EmptyMedia>
                <EmptyTitle>Belum ada pengumuman</EmptyTitle>
                <EmptyDescription>Kabar baru muncul di sini dan di lonceng notifikasi.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <Card v-for="one in mine" :key="one.id">
            <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                    <Badge v-if="!one.read">Baru</Badge>
                    <h3 class="font-medium break-words">{{ one.title }}</h3>
                </div>
                <CardDescription v-if="one.published_at">
                    Terbit {{ formatDateTime(one.published_at) }}
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p class="text-sm break-words whitespace-pre-line">{{ one.body }}</p>
                <Button v-if="one.attachment" as-child size="sm" variant="outline" class="max-w-full self-start">
                    <a :href="organizationRoutes.announcementAttachment(one.id)">
                        <DownloadIcon aria-hidden="true" />
                        <span class="truncate">Unduh {{ one.attachment }}</span>
                    </a>
                </Button>
                <PollPanel v-if="one.poll" :id="one.id" :tenant="tenant" :poll="one.poll" ballot />
                <Button
                    v-if="!one.read"
                    size="sm"
                    variant="outline"
                    class="self-start"
                    :disabled="action.processing"
                    @click="markRead(one.id)"
                >
                    <CheckIcon aria-hidden="true" />
                    Tandai sudah dibaca
                </Button>
            </CardContent>
        </Card>
    </section>
</template>
