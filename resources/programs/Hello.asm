; Hello: a bit of everything the picture can do at once.
;
; Two planes that look like five, as every line can be moved on its own; a
; sky that changes colour on its way down; a sun; and sixteen balls.

NAME    macro
        dc.b    'HELLO FROM MACMEGA'
        endm

        include "lib/start.i"

MOUNTAINS equ   TILES           ; 32 tiles across and 8 down
WATER   equ     MOUNTAINS+256   ; 9 down
NEAR    equ     WATER+288       ; 5 down
CLOUDS  equ     NEAR+160        ; 3 down
SUN     equ     CLOUDS+96
BALLS   equ     SUN+64
SEA     equ     152             ; the line the water starts on

; The command that says where in a plane: its address, row and column.
at      macro
        move.l  #$40000000+((((\1)+(\2)*WIDE+(\3)*2)&$3FFF)<<16)+((\1)>>14),a0
        endm
; A picture 32 tiles across, twice: a plane's 64.
strip   macro                   ; plane, row, first tile, how many rows
        at      \1,\2,0
        move.w  #\3,d2
        moveq   #32,d0
        moveq   #\4,d1
        bsr     Lay
        at      \1,\2,32
        move.w  #\3,d2
        moveq   #32,d0
        moveq   #\4,d1
        bsr     Lay
        endm

        rsset   Mine
SkyAt   rs.l    1

Main:   VRAM    TILES*32
        lea     Mountains,a0
        move.l  #SpritesEnd-Mountains,d0
        bsr     Copy
        CRAM    0
        lea     Palette,a0
        move.l  #128,d0
        bsr     Copy

        strip   PLANE_B,11,$2000+MOUNTAINS,8
        strip   PLANE_B,19,$2000+WATER,9
        strip   PLANE_A,23,$4000+NEAR,5
        strip   PLANE_A,9,$4000+CLOUDS,3
        at      PLANE_A,3,11
        move.l  a0,VDP_CTRL
        lea     Title,a0
        move.w  #$8000,d1       ; (In front.)
        bsr     Print
        at      PLANE_A,6,5
        move.l  a0,VDP_CTRL
        lea     Words,a0
        move.w  #$A000,d1
        bsr     Print

        move.w  #$8A05,VDP_CTRL ; a line interrupt, every six
        move.w  #$8014,VDP_CTRL
        move.l  #Sky,SkyAt
        bsr     Lines
        bsr     Balls
        bsr     Begin

.loop:  bsr     Lines
        bsr     Balls
        bsr     Wait
        bra.s   .loop

; The sky's colour starts again at the top.
Blank:  move.l  #Sky+2,SkyAt
        CRAM    0
        move.w  Sky,VDP_DATA
        rts
; And changes on its way down.
Line:   move.l  SkyAt,a0
        cmp.l   #SkyEnd,a0
        beq.s   .done
        CRAM    0
        move.w  (a0)+,VDP_DATA
        move.l  a0,SkyAt
.done:  rts

; How far every line's moved, for both planes. Whatever's further away goes slower.
Lines:  lea     Across,a0
        move.l  Frame,d7
        move.w  d7,d6
        lsr.w   #2,d6
        neg.w   d6
        swap    d6
        move.w  d7,d6
        lsr.w   #3,d6
        neg.w   d6              ; the clouds, and the mountains behind them
        moveq   #0,d0
        move.w  d6,d0
        moveq   #71,d1          ; the words stay where they are
.words: move.l  d0,(a0)+
        dbf     d1,.words
        moveq   #SEA-72-1,d1
.sky:   move.l  d6,(a0)+
        dbf     d1,.sky

        ; The water: each line a bit quicker than the last, and with waves.
        moveq   #0,d2           ; which
        moveq   #0,d3
        sub.w   d7,d3           ; what's nearest goes at two dots a frame
        add.w   d3,d3
        swap    d3
        lea     Swell,a1
.water: move.w  d2,d0
        mulu    #10,d0
        sub.w   d7,d0
        sub.w   d7,d0
        and.w   #$FE,d0
        move.w  (a1,d0.w),d0
        move.w  d2,d1           ; the waves are bigger the nearer they are
        addq.w  #8,d1
        muls    d1,d0
        asr.l   #6,d0
        moveq   #0,d1
        move.w  d7,d1
        and.w   #$3FF,d1
        move.w  d2,d4
        addq.w  #8,d4
        mulu    d4,d1
        lsr.l   #6,d1
        sub.w   d1,d0
        move.w  d0,d3
        move.l  d3,(a0)+
        addq.w  #1,d2
        cmp.w   #224-SEA,d2
        bne.s   .water
        rts

; Sixteen, round and round; and the sun, which is four big sprites, behind it all.
Balls:  lea     Sprites,a0
        lea     Round,a1
        lea     Tall,a2
        move.l  Frame,d7
        moveq   #0,d6
.each:  move.w  d6,d0           ; which one, sixteen apart, and how long it's been
        lsl.w   #4,d0
        add.w   d7,d0
        and.w   #$FF,d0
        move.w  d0,d1
        add.w   d1,d1
        add.w   d7,d0
        add.w   d7,d0
        and.w   #$FF,d0
        add.w   d0,d0
        move.w  (a2,d0.w),(a0)+
        move.w  d6,d2
        addq.w  #1,d2
        or.w    #$0500,d2       ; two tiles by two, and which is next
        move.w  d2,(a0)+
        moveq   #0,d0
        move.w  d6,d0
        divu    #3,d0
        swap    d0
        lsl.w   #2,d0
        add.w   #$E000+BALLS,d0
        move.w  d0,(a0)+
        move.w  (a1,d1.w),(a0)+
        addq.w  #1,d6
        cmp.w   #16,d6
        bne.s   .each
        move.l  #((128+76)<<16)+$0F11,(a0)+
        move.l  #(($4000+SUN)<<16)+128+128,(a0)+
        move.l  #((128+76)<<16)+$0F12,(a0)+
        move.l  #(($4000+SUN+16)<<16)+128+160,(a0)+
        move.l  #((128+108)<<16)+$0F13,(a0)+
        move.l  #(($4000+SUN+32)<<16)+128+128,(a0)+
        move.l  #((128+108)<<16)+$0F00,(a0)+
        move.l  #(($4000+SUN+48)<<16)+128+160,(a0)+
        rts

Title:  dc.b    'HELLO FROM MACMEGA',0
Words:  dc.b    'TWO PLANES, SPRITES, LINES, FM',0
        even
Round:  sine.w  256,128,128+152
Tall:   sine.w  256,28,128+100
Swell:  sine.w  128,14

; A line interrupt's colour each: dusk.
Sky:    rgb     $000024,$000024,$000048,$000048,$00006D,$24006D,$24006D,$480091,$480091,$6D0091
        rgb     $6D0091,$91006D,$91006D,$B6246D,$B62448,$DA2448,$DA4848,$FF4824,$FF6D24,$FF6D24
        rgb     $FF9124,$FF9148,$FFB648,$FFB66D,$FFDA6D,$240048
SkyEnd:

Palette:
        rgb     0,$FFFFFF,$480024,0,0,0,0,0,0,0,0,0,0,0,0,0
        rgb     0,$FFDADA,$B691DA,$6D48B6,$480091,$24006D,$240048,$480048,$910048,$FF6D24,$FFDA91,0,0,0,0,0
        rgb     0,$FFDA48,$FFB624,$FF6D24,$DA2448,0,$000000,$240024,$FF9191,$DA4848,$91246D,0,0,0,0,0
        rgb     0,$FFDADA,$FF6D6D,$DA2424,$910000,$480024,$DADAFF,$6D91FF,$2448DA,$000091,$000048,$FFFFDA,$FFDA48,$DA9100,$914800,$482400

        include "lib/hello.i"

Song:   z80     $C00
        include "lib/dusk.z"
        endz80
SongEnd:
