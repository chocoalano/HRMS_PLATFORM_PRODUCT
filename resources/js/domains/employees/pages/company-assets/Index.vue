<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PackageIcon, PlusIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { employeeRoutes } from '../../api/routes';
import { useInventoryActions } from '../../composables/useInventoryActions';
import { assetKindLabels, assetStatusLabels } from '../../schemas/labels';
import type { InventoryAsset } from '../../types';

const props = defineProps<{
    tenant: string;
    assets: InventoryAsset[];
    can: { update: boolean };
}>();

const { adding, addition, add, editing, change, startEditing, save } = useInventoryActions(props.tenant);

const kinds = Object.entries(assetKindLabels).map(([value, label]) => ({ value, label }));
const statuses = Object.entries(assetStatusLabels).map(([value, label]) => ({ value, label }));
/** Only a handover makes something held, so it is not offered when correcting a thing. */
const settable = statuses.filter((status) => status.value !== 'assigned');
const filters = [{ value: '', label: 'Semua status' }, ...statuses];

const status = ref('');
const term = ref('');
const shown = computed(() => {
    const needle = term.value.trim().toLowerCase();

    return props.assets.filter(
        (asset) =>
            (status.value === '' || asset.status === status.value) &&
            (needle === '' ||
                [asset.code, asset.name, asset.serial ?? '', asset.holder?.full_name ?? ''].some((text) =>
                    text.toLowerCase().includes(needle),
                )),
    );
});

const guide = computed(() => ({
    id: 'aset',
    tour: [
        {
            target: 'tambah',
            title: 'Daftarkan aset',
            text: 'Laptop, ponsel, kendaraan, atau kartu akses didaftarkan di sini agar serah terimanya tercatat.',
        },
        { target: 'kosong', title: 'Belum ada aset', text: 'Daftar aset muncul di sini setelah ada yang didaftarkan.' },
        {
            target: 'saring',
            title: 'Cari dan saring',
            text: 'Cari menurut kode, nama, nomor seri, atau pemegang, atau saring menurut status.',
        },
        {
            target: 'daftar',
            title: 'Daftar aset',
            text: 'Tiap kotak menunjukkan keadaan aset dan siapa yang memegangnya.',
        },
    ],
    steps: [
        'Daftar ini berisi semua aset perusahaan beserta keadaannya dan siapa yang memegang.',
        'Saring menurut status atau cari dengan kode, nama, nomor seri, atau nama pemegang.',
        ...(props.can.update
            ? [
                  'Tekan Tambah aset untuk mendaftarkan barang baru.',
                  'Serah terima dan pengembalian dicatat di halaman karyawan.',
              ]
            : []),
    ],
}));
</script>

<template>
    <PageHeader :guide="guide" title="Aset perusahaan" description="Inventaris barang yang dipinjamkan ke karyawan.">
        <template v-if="can.update && !adding" #actions>
            <Button data-tour="tambah" @click="adding = true">
                <PlusIcon aria-hidden="true" />
                Tambah aset
            </Button>
        </template>
    </PageHeader>

    <Card v-if="adding" class="mb-6">
        <CardHeader>
            <h2 class="text-base font-medium">Aset baru</h2>
        </CardHeader>
        <CardContent>
            <form class="flex flex-col gap-4" @submit.prevent="add">
                <div class="grid gap-4 sm:grid-cols-2">
                    <div class="flex flex-col gap-2">
                        <Label for="new_code">Kode aset (kosongkan untuk dibuat otomatis)</Label>
                        <Input id="new_code" v-model="addition.code" autocomplete="off" />
                        <p v-if="addition.errors.code" class="text-sm text-destructive">{{ addition.errors.code }}</p>
                    </div>
                    <div class="flex flex-col gap-2">
                        <Label for="new_kind">Jenis aset</Label>
                        <OptionSelect id="new_kind" v-model="addition.kind" class="w-full" :options="kinds" />
                        <p v-if="addition.errors.kind" class="text-sm text-destructive">{{ addition.errors.kind }}</p>
                    </div>
                    <div class="flex flex-col gap-2">
                        <Label for="new_name">Nama aset</Label>
                        <Input id="new_name" v-model="addition.name" autocomplete="off" />
                        <p v-if="addition.errors.name" class="text-sm text-destructive">{{ addition.errors.name }}</p>
                    </div>
                    <div class="flex flex-col gap-2">
                        <Label for="new_serial">Nomor seri (opsional)</Label>
                        <Input id="new_serial" v-model="addition.serial" autocomplete="off" />
                        <p v-if="addition.errors.serial" class="text-sm text-destructive">
                            {{ addition.errors.serial }}
                        </p>
                    </div>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="addition.processing">
                        {{ addition.processing ? 'Menyimpan…' : 'Simpan' }}
                    </Button>
                    <Button type="button" variant="outline" :disabled="addition.processing" @click="adding = false">
                        Tutup
                    </Button>
                </div>
            </form>
        </CardContent>
    </Card>

    <div data-tour="saring" v-if="assets.length" class="mb-4 grid gap-3 sm:grid-cols-[minmax(0,1fr)_14rem]">
        <Input
            v-model="term"
            type="search"
            aria-label="Cari aset"
            placeholder="Kode, nama, nomor seri, atau pemegang"
        />
        <OptionSelect v-model="status" class="w-full" aria-label="Saring menurut status" :options="filters" />
    </div>

    <Empty data-tour="kosong" v-if="!assets.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><PackageIcon /></EmptyMedia>
            <EmptyTitle>Belum ada aset</EmptyTitle>
            <EmptyDescription>
                Daftarkan laptop, ponsel, kendaraan, atau kartu akses agar serah terimanya bisa dicatat.
            </EmptyDescription>
        </EmptyHeader>
    </Empty>
    <p v-else-if="!shown.length" class="text-sm text-muted-foreground">Tidak ada aset yang cocok dengan saringan.</p>

    <ul data-tour="daftar" v-else class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        <li v-for="asset in shown" :key="asset.id">
            <Card class="h-full">
                <CardHeader class="flex flex-wrap items-start justify-between gap-2">
                    <div class="min-w-0">
                        <h2 class="text-base font-medium break-words">{{ asset.name }}</h2>
                        <p class="text-sm text-muted-foreground">
                            {{ asset.code }} · {{ assetKindLabels[asset.kind] }}
                        </p>
                    </div>
                    <Badge :variant="asset.status === 'available' ? 'default' : 'secondary'">
                        {{ assetStatusLabels[asset.status] }}
                    </Badge>
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <p v-if="asset.serial" class="text-sm">Nomor seri {{ asset.serial }}</p>
                    <p v-if="asset.holder" class="text-sm">
                        Dipegang
                        <Link :href="employeeRoutes.show(asset.holder.id)" class="font-medium underline">
                            {{ asset.holder.full_name }}
                        </Link>
                    </p>

                    <template v-if="can.update">
                        <form v-if="editing === asset.id" class="flex flex-col gap-2" @submit.prevent="save(asset.id)">
                            <Label :for="`name_${asset.id}`">Nama aset</Label>
                            <Input :id="`name_${asset.id}`" v-model="change.name" autocomplete="off" />
                            <p v-if="change.errors.name" class="text-sm text-destructive">{{ change.errors.name }}</p>
                            <Label :for="`kind_${asset.id}`">Jenis aset</Label>
                            <OptionSelect
                                :id="`kind_${asset.id}`"
                                v-model="change.kind"
                                class="w-full"
                                :options="kinds"
                            />
                            <Label :for="`serial_${asset.id}`">Nomor seri</Label>
                            <Input :id="`serial_${asset.id}`" v-model="change.serial" autocomplete="off" />
                            <p v-if="change.errors.serial" class="text-sm text-destructive">
                                {{ change.errors.serial }}
                            </p>
                            <template v-if="asset.status !== 'assigned'">
                                <Label :for="`status_${asset.id}`">Status</Label>
                                <OptionSelect
                                    :id="`status_${asset.id}`"
                                    v-model="change.status"
                                    class="w-full"
                                    :options="settable"
                                />
                            </template>
                            <p v-if="change.errors.status" class="text-sm text-destructive">
                                {{ change.errors.status }}
                            </p>
                            <div class="flex flex-wrap gap-2">
                                <Button type="submit" size="sm" :disabled="change.processing">Simpan</Button>
                                <Button type="button" variant="outline" size="sm" @click="editing = null">
                                    Tidak jadi
                                </Button>
                            </div>
                        </form>
                        <Button v-else variant="outline" size="sm" class="self-start" @click="startEditing(asset)">
                            Ubah
                        </Button>
                    </template>
                </CardContent>
            </Card>
        </li>
    </ul>
</template>
