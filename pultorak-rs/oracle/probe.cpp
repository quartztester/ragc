// Headless oracle driver for Pultorak-Simulator-1.16 (stock engine TUs,
// unmodified). Replaces console TU AGCmain.cpp (MSVC conio/_getch;
// evidence-skipped). genAGCStates() and loadEPROM() are duplicated verbatim
// from stock AGCmain.cpp (lines 140-190, 313-380) minus cout lines.
// Front-panel events are scripted via argv so the run is deterministic.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "reg.h"
#include "TPG.h"
#include "MON.h"
#include "SCL.h"
#include "SEQ.h"
#include "INP.h"
#include "OUT.h"
#include "BUS.h"
#include "DSP.h"
#include "ADR.h"
#include "PAR.h"
#include "MBF.h"
#include "MEM.h"
#include "CTR.h"
#include "INT.h"
#include "KBD.h"
#include "CRG.h"
#include "ALU.h"
#include "CPM.h"
#include "CLK.h"

//-----------------------------------------------------------------------
// verbatim from stock AGCmain.cpp: CONTROL LOGIC
void
genAGCStates()
{
  CPM::controlPulseMatrix();
  BUS::glbl_READ_BUS = 0;
  MEM::MEM_DATA_BUS = 0;
  MEM::MEM_PARITY_BUS = 0;
  int i;
  for (i = 0; i < MAXPULSES && SEQ::glbl_cp[i] != NO_PULSE; i++)
    {
      CLK::doexecR(SEQ::glbl_cp[i]);
    }
  ALU::glbl_BUS = 0;
  for (i = 0; i < MAXPULSES && SEQ::glbl_cp[i] != NO_PULSE; i++)
    {
      CLK::doexecR_ALU(SEQ::glbl_cp[i]);
    }
  BUS::glbl_WRITE_BUS = BUS::glbl_READ_BUS;
  for (i = 0; i < MAXPULSES && SEQ::glbl_cp[i] != NO_PULSE; i++)
    {
      CLK::doexecR_ALU_OR(SEQ::glbl_cp[i]);
    }
  for (i = 0; i < MAXPULSES && SEQ::glbl_cp[i] != NO_PULSE; i++)
    {
      CLK::doexecW(SEQ::glbl_cp[i]);
    }
  SCL::doexecWP_SCL();
  SCL::doexecWP_F17();
  SCL::doexecWP_F13();
  SCL::doexecWP_F10();
  TPG::doexecWP_TPG();
}

// duplicated verbatim from stock AGCmain.cpp loadEPROM (cout lines removed)
static int loadBuf[0xffff + 1];
void
loadEPROM(char* fileName, bool highBytes)
{
  FILE* ifp = fopen(fileName, "r");
  if (!ifp)
    {
      perror("fopen failed for source file");
      exit(-1);
    }
  const int addressBytes = 3;
  const int sumCheckBytes = 1;
  char buf[4096];
  while (fgets(buf, 4096, ifp))
    {
      if (buf[0] != 'S')
        {
          fprintf(stderr, "Error reading start of EPROM record for: %s\n",
              fileName);
          exit(-1);
        }
      char tmp[256];
      strncpy(tmp, &buf[2], 2);
      tmp[2] = '\0';
      int totalByteCount = strtol(tmp, 0, 16);
      int mySumCheck = totalByteCount & 0xff;
      strncpy(tmp, &buf[4], 6);
      tmp[addressBytes * 2] = '\0';
      int address = strtol(tmp, 0, 16);
      mySumCheck = (mySumCheck + ((address & 0xff0000) >> 16)) % 256;
      mySumCheck = (mySumCheck + ((address & 0x00ff00) >> 8)) % 256;
      mySumCheck = (mySumCheck + ((address & 0x0000ff))) % 256;
      int dataBytes = totalByteCount - addressBytes - sumCheckBytes;
      int i = (addressBytes + 2) * 2;
      for (int j = 0; j < dataBytes; j++)
        {
          strncpy(tmp, &buf[i], 2);
          tmp[2] = '\0';
          int data = strtol(tmp, 0, 16);
          mySumCheck = (mySumCheck + data) % 256;
          if (highBytes)
            {
              loadBuf[address] = loadBuf[address] | ((data << 8) & 0xff00);
            }
          else
            {
              loadBuf[address] = loadBuf[address] | (data & 0xff);
            }
          address++;
          i += 2;
        }
      strncpy(tmp, &buf[i], 2);
      tmp[2] = '\0';
      int sumCheck = strtol(tmp, 0, 16);
      if (sumCheck != ((~mySumCheck) & 0xff))
        {
          fprintf(stderr, "sumCheck failed; file: %s\n", fileName);
          exit(-1);
        }
    }
  fclose(ifp);
}

// CPM variant: bit-flip words (stock CPM::readEPROM is compiled from stock
// TU; we just point it at fixture files) — CPM uses its own reader. Here we
// handle only the AGC memory image like stock loadMemory().
void
loadMemory(char* base)
{
  char fname[512];
  loadEPROM(strcat(strcpy(fname, base), "_H.hex"), true);
  loadEPROM(strcat(strcpy(fname, base), "_L.hex"), false);
  for (int address = 1024; address < 1024 * (NUMFBANK + 1); address++)
    MEM::writeMemory(address, loadBuf[address]);
}

static const char* REGNAMES[41] = { "IN0", "IN1", "IN2", "IN3", "OUT1", "OUT2",
    "OUT3", "OUT4", "G", "G15", "S", "BNK", "SQ", "B", "Q", "Z", "LP", "A", "X",
    "Y", "U", "STA", "STB", "SNI", "LOOPCTR", "CI", "BR1", "BR2", "UpCELL",
    "DnCELL", "RPCELL", "INHINT1", "INH", "P", "P2", "PALM", "SG", "SCL", "F17",
    "F13", "F10" };

void
dump(long cyc)
{
  printf("C %ld", cyc);
  for (int i = 0; i < 41; i++)
    printf(" %s=%06o", REGNAMES[i], CLK::registerList[i]->read());
  printf("\n");
  printf("B %ld R=%06o W=%06o A=%06o MD=%06o MP=%01o SSN=%d CP=%s\n", cyc,
      BUS::glbl_READ_BUS, BUS::glbl_WRITE_BUS, ALU::glbl_BUS,
      MEM::MEM_DATA_BUS, MEM::MEM_PARITY_BUS, (int) SEQ::glbl_subseq,
      SEQ::getControlPulses());
  printf("M %ld RUN=%d PURST=%d STEP=%d INST=%d FCLK=%d SA=%d SCL_ENAB=%d kbd=%02o rupt=%d%d%d%d%d pcU=%d%d%d%d%d%d%d%d pcD=%d%d%d%d%d%d%d%d\n",
      cyc, MON::RUN, MON::PURST, MON::STEP, MON::INST, MON::FCLK, MON::SA,
      MON::SCL_ENAB, (int) KBD::kbd, INT::rupt[0], INT::rupt[1], INT::rupt[2],
      INT::rupt[3], INT::rupt[4], CTR::pcUp[0], CTR::pcUp[1], CTR::pcUp[2],
      CTR::pcUp[3], CTR::pcUp[4], CTR::pcUp[5], CTR::pcUp[6], CTR::pcUp[7],
      CTR::pcDn[0], CTR::pcDn[1], CTR::pcDn[2], CTR::pcDn[3], CTR::pcDn[4],
      CTR::pcDn[5], CTR::pcDn[6], CTR::pcDn[7]);
  printf("D %ld MEM20=%06o TIME1=%06o TIME2=%06o TIME3=%06o TIME4=%06o OV=%06o UPLINK=%06o ZRUPT=%06o BRUPT=%06o CADR=%06o\n",
      cyc, MEM::readMemory(020), MEM::readMemory(036), MEM::readMemory(035),
      MEM::readMemory(037), MEM::readMemory(040), MEM::readMemory(034),
      MEM::readMemory(041), MEM::readMemory(024), MEM::readMemory(025),
      ADR::getEffectiveAddress());
  char dsp[64];
  int n = 0;
  char chars[20] = { DSP::MD1, DSP::MD2, DSP::VD1, DSP::VD2, DSP::ND1, DSP::ND2,
      DSP::R1S, DSP::R1D1, DSP::R1D2, DSP::R1D3, DSP::R1D4, DSP::R1D5,
      DSP::R2S, DSP::R2D1, DSP::R2D2, DSP::R3S, DSP::R3D4, DSP::R3D5,
      (char) DSP::R3SP, (char) DSP::R3SM };
  for (n = 0; n < 20; n++)
    sprintf(&dsp[n * 2], "%02x", (unsigned char) chars[n]);
  dsp[40] = '\0';
  printf("S %ld DSP=%s flash=%d sp=%d%d%d%d%d%d\n", cyc, dsp, DSP::flash,
      DSP::R1SP, DSP::R1SM, DSP::R2SP, DSP::R2SM, DSP::R3SP, DSP::R3SM);
}

// scripted events: --key=CYC:CODE (CODE octal), --purst0=CYC, --run1=CYC
struct Ev { long cyc; char kind; int code; };
static Ev evs[256];
static int nevs = 0;

int
main(int argc, char** argv)
{
  char fixture[512] = ".";
  long cycles = 15000;
  nevs = 0;
  for (int i = 1; i < argc; i++)
    {
      if (!strncmp(argv[i], "--fixtures=", 11))
        strcpy(fixture, argv[i] + 11);
      else if (!strncmp(argv[i], "--cycles=", 9))
        cycles = atol(argv[i] + 9);
      else if (!strncmp(argv[i], "--purst0=", 9))
        { evs[nevs].cyc = atol(argv[i] + 9); evs[nevs].kind = 'p'; nevs++; }
      else if (!strncmp(argv[i], "--run1=", 7))
        { evs[nevs].cyc = atol(argv[i] + 7); evs[nevs].kind = 'r'; nevs++; }
      else if (!strncmp(argv[i], "--step1=", 8))
        { evs[nevs].cyc = atol(argv[i] + 8); evs[nevs].kind = 's'; nevs++; }
      else if (!strncmp(argv[i], "--key=", 6))
        {
          evs[nevs].cyc = atol(argv[i] + 6);
          char* c = strchr(argv[i], ':');
          evs[nevs].kind = 'k';
          evs[nevs].code = c ? (int) strtol(c + 1, 0, 8) : 0;
          nevs++;
        }
    }
  char fname[512];
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM1_8.hex"), CPM::EPROM1_8);
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM9_16.hex"), CPM::EPROM9_16);
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM17_24.hex"), CPM::EPROM17_24);
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM25_32.hex"), CPM::EPROM25_32);
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM33_40.hex"), CPM::EPROM33_40);
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM41_48.hex"), CPM::EPROM41_48);
  CPM::readEPROM(strcat(strcpy(fname, fixture), "/CPM49_56.hex"), CPM::EPROM49_56);
  loadMemory(strcat(strcpy(fname, fixture), "/agc"));
  genAGCStates(); // stock main() calls this once before the loop
  dump(0);
  for (long i = 1; i <= cycles; i++)
    {
      for (int e = 0; e < nevs; e++)
        {
          if (evs[e].cyc != i)
            continue;
          if (evs[e].kind == 'p')
            MON::PURST = 0;
          else if (evs[e].kind == 'r')
            MON::RUN = 1;
          else if (evs[e].kind == 's')
            MON::STEP = 1;
          else if (evs[e].kind == 'k')
            KBD::keypress((keyInType) evs[e].code);
        }
      CLK::clkAGC();
      genAGCStates();
      dump(i);
    }
  return 0;
}
