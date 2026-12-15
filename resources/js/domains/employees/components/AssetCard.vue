<script setup lang="ts">
import { DatePicker } from '@/shared/components/ui/date-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { PlusIcon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { useAssetActions } from '../composables/useAssetActions';
import { assetKindLabels } from '../schemas/labels';
import type { Asset, InventoryAsset } from '../types';
import AssetList from './AssetList.vue';

const props = defineProps<{
    tenant: string;
    employeeId: number;
    assets: Asset[];
    /** What is in stock and can be handed over now. */
    available: InventoryAsset[];
    canUpdate: boolean;
}>();

const { handingOver, handover, handOver, returning, giveBack, startReturning, takeBack } = useAssetActions(
    props.tenant,
    () => props.employeeId,
);

/** Why taking something back was refused, when it was not about what was typed. */
const refused = computed(() => (giveBack.errors as Record<string, string | undefined>).asset);

const kinds = Object.entries(assetKindLabels).map(([value, label]) => ({ value, label }));
const outcomes = [
    { value: 'available', label: 'Baik, bisa dipakai lagi' },
    { value: 'maintenance', label: 'Perlu perbaikan' },
    { value: 'lost', label: 'Hilang' },
];

/** The code of the thing picked from stock; empty for one the inventory does not have yet. */
const picked = ref('');
const stock = computed(() => [
    { value: '', label: 'Aset baru, belum ada di inventaris' },
    ...props.available.map((item) => ({ value: item.code, label: `${item.code} · ${item.name}` })),
]);
watch(picked, (code) => {
    const item = props.available.find((candidate) => candidate.code === code);
    handover.code = item?.code ?? '';
    handover.kind = item?.kind ?? 'laptop';
    handover.name = item?.name ?? '';
    handover.serial = item?.serial ?? '';
});
watch(handingOver, () => {
    picked.value = '';
});
</script>

<template>
    <Card>
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <h2 class="text-base font-medium">Aset perusahaan</h2>
            <Button v-if="canUpdate && !handingOver" variant="outline" size="sm" @click="handingOver = true">
                <PlusIcon aria-hidden="true" />
                Serahkan aset
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-5">
            <form v-if="handingOver" class="flex flex-col gap-4 rounded-md border p-4" @submit.prevent="handOver">
                <div class="grid gap-4 sm:grid-cols-2">
                    <div v-if="available.length" class="flex flex-col gap-2 sm:col-span-2">
                        <Label for="asset_stock">Ambil dari inventaris</Label>
                        <OptionSelect id="asset_stock" v-model="picked" class="w-full" :options="stock" />
                        <p v-if="picked && handover.errors.code" class="text-sm text-destructive">
                            {{ handover.errors.code }}
                        </p>
                    </div>
                    <div v-if="!picked" class="flex flex-col gap-2 sm:col-span-2">
                        <Label for="asset_code">Kode aset (kosongkan untuk dibuat otomatis)</Label>
                        <Input id="asset_code" v-model="handover.code" autocomplete="off" />
                        <p v-if="handover.errors.code" class="text-sm text-destructive">{{ handover.errors.code }}</p>
                    </div>
                    <div v-if="!picked" class="flex flex-col gap-2">
                        <Label for="asset_kind">Jenis aset</Label>
                        <OptionSelect id="asset_kind" v-model="handover.kind" class="w-full" :options="kinds" />
                        <p v-if="handover.errors.kind" class="text-sm text-destructive">{{ handover.errors.kind }}</p>
                    </div>
                    <div v-if="!picked" class="flex flex-col gap-2">
                        <Label for="asset_name">Nama aset</Label>
                        <Input id="asset_name" v-model="handover.name" autocomplete="off" required />
                        <p v-if="handover.errors.name" class="text-sm text-destructive">{{ handover.errors.name }}</p>
                    </div>
                    <div v-if="!picked" class="flex flex-col gap-2">
                        <Label for="asset_serial">Nomor seri (opsional)</Label>
                        <Input id="asset_serial" v-model="handover.serial" autocomplete="off" />
                        <p v-if="handover.errors.serial" class="text-sm text-destructive">
                            {{ handover.errors.serial }}
                        </p>
                    </div>
                    <div class="flex flex-col gap-2">
                        <Label for="asset_handed_over_on">Tanggal serah terima</Label>
                        <DatePicker id="asset_handed_over_on" v-model="handover.handed_over_on" />
                        <p v-if="handover.errors.handed_over_on" class="text-sm text-destructive">
                            {{ handover.errors.handed_over_on }}
                        </p>
                    </div>
                    <div class="flex flex-col gap-2 sm:col-span-2">
                        <Label for="asset_condition">Kondisi (opsional)</Label>
                        <Input id="asset_condition" v-model="handover.condition" autocomplete="off" />
                        <p v-if="handover.errors.condition" class="text-sm text-destructive">
                            {{ handover.errors.condition }}
                        </p>
                    </div>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="handover.processing">
                        {{ handover.processing ? 'Menyimpan…' : 'Simpan' }}
                    </Button>
                    <Button
                        type="button"
                        variant="outline"
                        :disabled="handover.processing"
                        @click="handingOver = false"
                    >
                        Tutup
                    </Button>
                </div>
            </form>

            <Notice v-if="refused" tone="danger">{{ refused }}</Notice>

            <AssetList :assets="assets">
                <template #actions="{ asset }">
                    <template v-if="canUpdate && !asset.returned_on">
                        <form
                            v-if="returning === asset.id"
                            class="flex flex-col gap-2"
                            @submit.prevent="takeBack(asset.id)"
                        >
                            <Label for="returned_on">Tanggal kembali</Label>
                            <DatePicker id="returned_on" v-model="giveBack.returned_on" />
                            <p v-if="giveBack.errors.returned_on" class="text-sm text-destructive">
                                {{ giveBack.errors.returned_on }}
                            </p>
                            <Label for="return_outcome">Keadaan setelah kembali</Label>
                            <OptionSelect
                                id="return_outcome"
                                v-model="giveBack.outcome"
                                class="w-full"
                                :options="outcomes"
                            />
                            <Label for="return_condition">Kondisi saat kembali (opsional)</Label>
                            <Input id="return_condition" v-model="giveBack.return_condition" autocomplete="off" />
                            <p v-if="giveBack.errors.return_condition" class="text-sm text-destructive">
                                {{ giveBack.errors.return_condition }}
                            </p>
                            <div class="flex flex-wrap gap-2">
                                <Button type="submit" size="sm" :disabled="giveBack.processing">Simpan</Button>
                                <Button type="button" variant="outline" size="sm" @click="returning = null">
                                    Tidak jadi
                                </Button>
                            </div>
                        </form>
                        <Button v-else variant="outline" size="sm" class="self-start" @click="startReturning(asset.id)">
                            Catat pengembalian
                        </Button>
                    </template>
                </template>
            </AssetList>
        </CardContent>
    </Card>
</template>
