<script setup lang="ts">
import { ExternalLinkIcon, PlusIcon, Trash2Icon } from '@lucide/vue';
import { ref } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { useChannelPosts } from '../composables/useReports';
import type { ChannelPost } from '../types/requisition';

const props = defineProps<{ tenant: string; today: string; requisition: number; posts: ChannelPost[] }>();

const adding = ref(false);
const { form, removal, errorOf, save, remove } = useChannelPosts(props.tenant, props.today, () => props.requisition);
</script>

<template>
    <Card data-tour="publikasi">
        <CardHeader>
            <h2 class="text-base font-medium">Publikasi lowongan</h2>
            <CardDescription
                >Catatan di mana lowongan ini dipasang. Aplikasi tidak mengirim apa pun ke luar.</CardDescription
            >
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <p v-if="!posts.length" class="text-sm text-muted-foreground">Belum ada catatan publikasi.</p>
            <ul v-else class="divide-y">
                <li
                    v-for="one in posts"
                    :key="one.id"
                    class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0 last:pb-0"
                >
                    <span class="min-w-0 text-sm">
                        <span class="font-medium break-words">{{ one.channel }}</span>
                        <span class="text-muted-foreground"> · {{ formatDate(one.posted_on) }}</span>
                        <a
                            v-if="one.link"
                            :href="one.link"
                            target="_blank"
                            rel="noopener noreferrer"
                            class="flex items-center gap-1 break-all underline underline-offset-4"
                        >
                            {{ one.link }}
                            <ExternalLinkIcon aria-hidden="true" class="size-3 shrink-0" />
                        </a>
                    </span>
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="`Hapus catatan ${one.channel}`"
                        :disabled="removal.processing"
                        @click="remove(one.id)"
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </li>
            </ul>
            <Button v-if="!adding" variant="outline" size="sm" class="w-fit" @click="adding = true">
                <PlusIcon aria-hidden="true" />
                Catat publikasi
            </Button>
            <form
                v-else
                novalidate
                class="flex flex-col gap-3 border-t pt-4"
                @submit.prevent="save(() => (adding = false))"
            >
                <FormField id="cp-channel" v-slot="field" label="Kanal" :error="errorOf('channel')" required>
                    <Input
                        id="cp-channel"
                        v-model="form.channel"
                        maxlength="80"
                        autocomplete="off"
                        placeholder="Situs lowongan, media sosial, papan pengumuman"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="cp-link" v-slot="field" label="Tautan (opsional)" :error="errorOf('link')">
                    <Input
                        id="cp-link"
                        v-model="form.link"
                        type="url"
                        maxlength="500"
                        autocomplete="off"
                        placeholder="https://"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="cp-date" v-slot="field" label="Tanggal terbit" :error="errorOf('posted_on')" required>
                    <DatePicker
                        id="cp-date"
                        v-model="form.posted_on"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" size="sm" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                    <Button type="button" variant="outline" size="sm" @click="adding = false">Batal</Button>
                </div>
            </form>
        </CardContent>
    </Card>
</template>
