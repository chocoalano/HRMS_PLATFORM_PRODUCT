<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { networkRuleLabels } from '../schemas/labels';
import type { NetworkRule, WifiRow } from '../types';

// The networks a site holds clock-ins to: public addresses, and the Wi-Fi of the office.
defineProps<{ id: string; errors: Partial<Record<string, string>>; yourIp: string }>();

const addresses = defineModel<string>('addresses', { required: true });
const wifi = defineModel<WifiRow[]>('wifi', { required: true });
const rule = defineModel<NetworkRule>('rule', { required: true });

const rules = Object.entries(networkRuleLabels).map(([value, label]) => ({ value, label }));

function add() {
    wifi.value = [...wifi.value, { ssid: '', bssid: '' }];
}

function remove(row: number) {
    wifi.value = wifi.value.filter((_, at) => at !== row);
}

function change(row: number, part: 'ssid' | 'bssid', text: string | number) {
    wifi.value = wifi.value.map((one, at) => (at === row ? { ...one, [part]: String(text) } : one));
}
</script>

<template>
    <div class="flex flex-col gap-4 rounded-lg border p-4" role="group" aria-labelledby="site-network-title">
        <h3 id="site-network-title" class="text-sm font-medium">Jaringan absen (opsional)</h3>
        <p class="text-sm text-muted-foreground">
            Isi salah satu atau keduanya untuk membatasi absen ke jaringan kantor. Yang diisi harus cocok. Dikosongkan,
            jaringan tidak diperiksa.
        </p>
        <FormField
            :id="`${id}-addresses`"
            v-slot="field"
            label="Alamat IP publik kantor"
            :hint="`Alamat atau blok CIDR, dipisah koma atau baris. Alamat Anda sekarang: ${yourIp}.`"
            :error="errors.allowed_networks"
        >
            <Textarea
                :id="`${id}-addresses`"
                v-model="addresses"
                rows="2"
                placeholder="203.0.113.7, 198.51.100.0/24"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>

        <div class="flex flex-col gap-2">
            <p class="text-sm font-medium">Wi-Fi kantor</p>
            <p class="text-sm text-muted-foreground">
                Hanya aplikasi di ponsel yang bisa melaporkan Wi-Fi; absen dari browser tidak memenuhi syarat ini. BSSID
                (alamat pemancar) lebih sulit ditiru daripada nama.
            </p>
            <div v-for="(one, row) in wifi" :key="row" class="flex flex-col gap-1">
                <div class="flex flex-wrap items-start gap-2">
                    <FormField
                        :id="`${id}-ssid-${row}`"
                        v-slot="field"
                        class="min-w-40 flex-1"
                        label="Nama Wi-Fi"
                        :error="errors[`wifi.${row}.ssid`]"
                    >
                        <Input
                            :id="`${id}-ssid-${row}`"
                            :model-value="one.ssid ?? ''"
                            autocomplete="off"
                            maxlength="32"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="change(row, 'ssid', $event)"
                        />
                    </FormField>
                    <FormField
                        :id="`${id}-bssid-${row}`"
                        v-slot="field"
                        class="min-w-40 flex-1"
                        label="BSSID"
                        :error="errors[`wifi.${row}.bssid`]"
                    >
                        <Input
                            :id="`${id}-bssid-${row}`"
                            :model-value="one.bssid ?? ''"
                            autocomplete="off"
                            maxlength="17"
                            placeholder="aa:bb:cc:dd:ee:ff"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="change(row, 'bssid', $event)"
                        />
                    </FormField>
                    <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        class="mt-7"
                        :aria-label="`Hapus Wi-Fi ${row + 1}`"
                        @click="remove(row)"
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </div>
                <p v-if="one.ssid?.trim() && !one.bssid?.trim()" class="text-sm text-muted-foreground">
                    Tanpa BSSID, Wi-Fi apa pun dengan nama ini diterima, dan nama mudah ditiru.
                </p>
            </div>
            <Button type="button" variant="outline" size="sm" class="self-start" @click="add">
                <PlusIcon aria-hidden="true" />
                Tambah Wi-Fi
            </Button>
        </div>

        <FormField
            :id="`${id}-rule`"
            v-slot="field"
            label="Bila di luar jaringan"
            hint="Minta alasan dan tinjau dulu itu lebih aman dari salah ketik daftar; menolak mengunci absen bila daftar keliru."
            :error="errors.network_rule"
        >
            <OptionSelect
                :id="`${id}-rule`"
                v-model="rule"
                class="w-full"
                :options="rules"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
    </div>
</template>
