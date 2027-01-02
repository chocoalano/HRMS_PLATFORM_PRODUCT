<script setup lang="ts">
import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import {
    checkWithTaxOffice,
    columnMaps,
    FILING_LIMITS,
    filingSteps,
    notInTheFile,
    SOURCES_READ_ON,
    sources,
    stillHumans,
    TAX_OFFICE_HELP,
} from '../schemas/filing';
import { useAppName } from '@/shared/composables/useAppName';

const { appName, nameApp } = useAppName();

const who = {
    hrms: `Di ${appName.value}`,
    company: 'Perusahaan',
    'tax-office': 'Di DJP (oleh manusia)',
} as const;
const fills = {
    direct: 'Langsung',
    compare: 'Pembanding',
    none: 'Tidak dipakai',
    ask: 'Periksa ke DJP',
} as const;
</script>

<template>
    <Card data-tour="panduan-djp">
        <CardHeader>
            <h2 class="text-base font-medium">Dari berkas ini ke e-Bupot dan Coretax</h2>
            <CardDescription>
                Langkah, pemetaan kolom, dan hal yang tetap dikerjakan manusia di DJP. Sumber dibaca pada
                {{ SOURCES_READ_ON }}.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Notice v-for="line in FILING_LIMITS" :key="line" tone="info">{{ nameApp(line) }}</Notice>

            <Tabs default-value="steps" class="gap-4">
                <TabsList class="h-auto! max-w-full flex-wrap justify-start">
                    <TabsTrigger value="steps" class="h-8 flex-none px-3">Langkah</TabsTrigger>
                    <TabsTrigger value="columns" class="h-8 flex-none px-3">Pemetaan kolom</TabsTrigger>
                    <TabsTrigger value="humans" class="h-8 flex-none px-3">Tetap oleh manusia</TabsTrigger>
                    <TabsTrigger value="ask" class="h-8 flex-none px-3">Periksa ke DJP</TabsTrigger>
                    <TabsTrigger value="sources" class="h-8 flex-none px-3">Sumber</TabsTrigger>
                </TabsList>

                <TabsContent value="steps">
                    <ol class="flex flex-col gap-4">
                        <li v-for="(step, at) in filingSteps" :key="step.title" class="flex gap-3">
                            <span
                                class="flex size-6 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-medium"
                                aria-hidden="true"
                                >{{ at + 1 }}</span
                            >
                            <div class="min-w-0">
                                <p class="flex flex-wrap items-center gap-2 font-medium">
                                    {{ nameApp(step.title) }}
                                    <Badge variant="outline">{{ who[step.who] }}</Badge>
                                </p>
                                <p class="text-sm text-muted-foreground">{{ nameApp(step.text) }}</p>
                            </div>
                        </li>
                    </ol>
                </TabsContent>

                <TabsContent value="columns" class="flex flex-col gap-4">
                    <p class="text-sm text-muted-foreground">
                        Kolom kedua berkas {{ appName }}, dan isian di templat impor Coretax untuk Bukti Pemotongan A1
                        (nama isian dikutip dari templat resmi DJP bertanggal 7 November 2024; periksa versi terbaru).
                    </p>
                    <section v-for="group in columnMaps" :key="group.id" class="flex flex-col gap-3">
                        <h3 class="text-sm font-medium">{{ group.title }}</h3>
                        <ul class="flex flex-col gap-3 md:hidden">
                            <li v-for="one in group.items" :key="one.column" class="rounded-lg border p-3 text-sm">
                                <p class="flex flex-wrap items-center gap-2 font-medium">
                                    {{ nameApp(one.column) }}
                                    <Badge :variant="one.fills === 'ask' ? 'destructive' : 'outline'">{{
                                        fills[one.fills]
                                    }}</Badge>
                                </p>
                                <p class="mt-1">{{ nameApp(one.field) }}</p>
                                <p class="mt-1 text-muted-foreground">{{ nameApp(one.note) }}</p>
                            </li>
                        </ul>
                        <Table class="max-md:hidden">
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Kolom {{ appName }}</TableHead>
                                    <TableHead>Isian di templat DJP</TableHead>
                                    <TableHead>Pemakaian</TableHead>
                                    <TableHead>Catatan</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                <TableRow v-for="one in group.items" :key="one.column">
                                    <TableCell class="align-top font-medium whitespace-normal">{{
                                        nameApp(one.column)
                                    }}</TableCell>
                                    <TableCell class="align-top whitespace-normal">{{ nameApp(one.field) }}</TableCell>
                                    <TableCell class="align-top">
                                        <Badge :variant="one.fills === 'ask' ? 'destructive' : 'outline'">{{
                                            fills[one.fills]
                                        }}</Badge>
                                    </TableCell>
                                    <TableCell class="align-top text-sm whitespace-normal text-muted-foreground">{{
                                        nameApp(one.note)
                                    }}</TableCell>
                                </TableRow>
                            </TableBody>
                        </Table>
                    </section>
                    <div>
                        <p class="mb-2 text-sm font-medium">
                            Yang dikosongkan atau hanya diisi sebagai titik awal di berkas BPA1
                        </p>
                        <ul class="list-disc space-y-1 pl-5 text-sm">
                            <li v-for="line in notInTheFile" :key="line">{{ nameApp(line) }}</li>
                        </ul>
                    </div>
                </TabsContent>

                <TabsContent value="humans">
                    <ul class="list-disc space-y-1 pl-5 text-sm">
                        <li v-for="line in stillHumans" :key="line">{{ nameApp(line) }}</li>
                    </ul>
                </TabsContent>

                <TabsContent value="ask" class="flex flex-col gap-3">
                    <p class="text-sm text-muted-foreground">
                        Hal ini tidak dapat dipastikan dari sumber resmi yang dibaca, jadi tidak dituliskan sebagai
                        pasti. Periksa ke DJP:
                        {{ TAX_OFFICE_HELP }}
                    </p>
                    <ul class="list-disc space-y-1 pl-5 text-sm">
                        <li v-for="line in checkWithTaxOffice" :key="line">{{ nameApp(line) }}</li>
                    </ul>
                </TabsContent>

                <TabsContent value="sources">
                    <ul class="flex flex-col gap-3 text-sm">
                        <li v-for="one in sources" :key="one.address" class="min-w-0">
                            <Badge :variant="one.kind === 'resmi' ? 'outline' : 'secondary'">{{
                                one.kind === 'resmi' ? 'Resmi' : 'Sekunder'
                            }}</Badge>
                            <span class="ml-2 break-words">{{ one.label }}</span>
                            <span class="block break-all text-xs text-muted-foreground"
                                >{{ one.address }} (dibaca {{ SOURCES_READ_ON }})</span
                            >
                        </li>
                    </ul>
                </TabsContent>
            </Tabs>
        </CardContent>
    </Card>
</template>
